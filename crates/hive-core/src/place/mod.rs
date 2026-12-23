//! The place of a folder on a node: which spellings of a folder are one folder. No I/O.
//!
//! A harness reports the folder that a session works in as text, spelled as its system spells it.
//! On Windows `C:\src\shop`, `c:/src/shop/` and `\\?\C:\src\shop` name one folder, and on macOS
//! `/var/folders/x/shop` and `/private/var/folders/x/shop` do. The workspace of a session keeps the
//! id that its adapter derives from the folder as the harness reported it, byte for byte
//! (`WorkspaceId::derived`), so two spellings give two workspaces. The tree shows them as one
//! place (`hive_store::projections::tree::places`), from three readings:
//!
//! - [`Spelling::of`] reads a folder by the rules of the paths of its system alone: a spelling, and
//!   a key that the spellings of one folder share where the text can tell.
//! - [`mounts::Mounts`] reads the mount table of a Linux node, so that one folder reached through
//!   two bind mounts has one source.
//! - [`reach`] says whether a path that a file names may be asked of the file system of the node: not
//!   where its text leads to another machine. [`links`] works out where it leads through the links on
//!   its way, one at a time.
//! - What only the file system of the node can tell, a symbolic link, a junction, a short name of
//!   eight and three letters, the true case of a name, a folder of a drive seen through WSL, is
//!   told by the resolver of the ingest (`hive_store::ingest::places`), which reads the file system
//!   and spells what it finds with this module.
//!
//! # The rules of a spelling
//!
//! A spelling is the text that the rules below give, and its key is the text that two spellings
//! are compared by. A rule that needs the file system is no rule of this module.
//!
//! | System | Rule |
//! |---|---|
//! | Windows | `/` is read as `\`. |
//! | Windows | The prefixes `\\?\` and `\\.\` before a drive are taken away: `\\?\C:\src` is `C:\src`, and `\\?\C:` is `C:\`. `\\?\UNC\` and `\\.\UNC\` are read as `\\`. Before anything else they stay, as the name of a device: `\\?\Volume{...}\src` is read as a UNC path whose server is `?`. |
//! | Windows | A drive letter is upper case. |
//! | Windows | A folder that starts with `/`, one letter and `/` or its end, as Git Bash and MSYS spell it, and one that starts with `/cygdrive/` and one letter, as Cygwin spells it, is on that drive: `/c/src` is `C:\src`. |
//! | Windows | The administrative share of a drive on the node itself, `\\localhost\c$`, `\\127.0.0.1\c$` and `\\[::1]\c$`, is that drive: `C:\`. |
//! | Windows | The server `wsl$` is `wsl.localhost`. The server and the share of a UNC path are lower case. |
//! | Windows | `.` is dropped, and `..` takes away the name before it, as Windows reads a path by its text. A `..` at the root is dropped, and one at the start of a relative folder stays. |
//! | Windows | Separators in a row are one, but for the two that begin a UNC path. A separator at the end is dropped, but for the root of a drive, `C:\`. |
//! | Windows | A relative folder whose first name would read as a drive, as `c:` after `a\..\` does, is spelled with `.\` before it, so that it stays relative. |
//! | Windows | The key is the spelling in lower case, but for what stands below `\\wsl.localhost\<distro>\`, whose file system has case. |
//! | macOS | Separators in a row are one. A separator at the end is dropped, but for the root. |
//! | macOS | `.` is dropped. `..` stays: on a Unix system it is read after the link before it, which only the file system tells. |
//! | macOS | `/var`, `/tmp` and `/etc` are spelled under `/private`, where the system's links lead: `/var/x` is `/private/var/x`. |
//! | macOS | `/System/Volumes/Data` before a folder of the data volume that the system links to the root by a firmlink is taken away: `/System/Volumes/Data/Users/x` is `/Users/x`. Those folders are [`FIRMLINKED`]. |
//! | macOS | The names of these two rules are read in any case, as the file system of a Mac reads them. The key is the spelling in lower case: the file system of a Mac has no case by default. |
//! | Linux | Separators in a row are one. A separator at the end is dropped, but for the root. |
//! | Linux | `.` is dropped. `..` stays. |
//! | Linux | The key is the spelling. |
//!
//! A folder that is not absolute on its system is spelled by the same rules, and stays relative:
//! on Windows a folder of a drive that does not start at its root, `C:src`, stays so, and a folder
//! that starts at the root of no drive, `\src`, too. A relative folder of `.` alone is spelled as
//! empty text, which is no [`Folder`].
//!
//! Lower case is the lower case of each character by Unicode, read alone. No rule changes the
//! letters of a name in another way: two forms of one letter in Unicode, as the file system of a
//! Mac reads as one, are two spellings here.
//!
//! The spelling of a spelling is itself, with its key, so a folder spelled once can be spelled
//! again, and each folder above it ([`Spelling::ancestors`]) is a spelling as well. On macOS and
//! Linux a spelling that holds `..` has no folder above it by its text, since only the file system
//! knows the folder that `..` leaves: its folders above are itself alone.

pub use crate::event::workspace::{Folder, FolderError, System};

pub mod links;
pub mod mounts;
pub mod reach;

/// The folders of the data volume of macOS that the system links to the root by a firmlink, by
/// their path below `/System/Volumes/Data`. A folder below one of them may be spelled with
/// `/System/Volumes/Data` before it or without, and is one folder.
pub const FIRMLINKED: &[&str] = &[
    "/Applications",
    "/Library",
    "/Users",
    "/Volumes",
    "/cores",
    "/opt",
    "/private",
    "/usr/local",
];

/// The folder of macOS that holds the data volume, by its names.
const DATA_VOLUME: [&str; 3] = ["System", "Volumes", "Data"];

/// The folders at the root of macOS that the system links to the same folders under `/private`.
const UNDER_PRIVATE: [&str; 3] = ["var", "tmp", "etc"];

/// The server of WSL, as Windows names it, and as it named it before.
const WSL: &str = "wsl.localhost";
const WSL_BEFORE: &str = "wsl$";

/// The servers that name the node itself, whose administrative shares are its drives.
const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// A folder read by the rules of the paths of its system (the module doc): its spelling, and the
/// key that it is compared by.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Spelling {
    system: System,
    text: String,
    key: String,
}

impl Spelling {
    /// The spelling of a folder on a system, by the rules of the module doc.
    pub fn of(system: System, folder: &Folder) -> Self {
        Self::from_parts(system, &Parts::read(system, folder.as_str()))
    }

    /// The system whose rules spelled it.
    pub fn system(&self) -> System {
        self.system
    }

    /// The spelling.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The key: two spellings of one folder that the text can tell have one key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The spelling as a folder, or why it is none: a spelling that the rules left empty, or made
    /// longer than [`Folder::MOST`].
    pub fn folder(&self) -> Result<Folder, FolderError> {
        Folder::new(self.text.clone())
    }

    /// The folder and every folder above it, nearest first, to the root of its drive, its share or
    /// its system. A relative spelling ends at its first name. Each is spelled by the same rules,
    /// so a folder above has the key that its own spelling has.
    ///
    /// On macOS and Linux a spelling that holds `..` is the folder alone: `..` is read after the
    /// link before it, which only the file system tells, so the text names no folder above it.
    /// `/srv/shop/../next` is not within `/srv/shop`, and not within `/srv` either by its text.
    pub fn ancestors(&self) -> Vec<Spelling> {
        let parts = Parts::read(self.system, &self.text);
        if self.system != System::Windows && parts.names.iter().any(|name| name == "..") {
            return vec![self.clone()];
        }
        let last = usize::from(parts.start.is_relative() && !parts.names.is_empty());
        (last..=parts.names.len())
            .rev()
            .map(|kept| {
                let above = Parts {
                    start: parts.start.clone(),
                    names: parts.names[..kept].to_vec(),
                };
                Self::from_parts(self.system, &above)
            })
            .collect()
    }

    /// Whether this folder is `other` or stands below it, by their keys: whether `other` has the
    /// key of one of its [`ancestors`](Spelling::ancestors), on the same system. So a folder is
    /// within the root of its drive or its share, and a share is within no server.
    pub fn is_within(&self, other: &Spelling) -> bool {
        self.system == other.system && self.ancestors().iter().any(|above| above.key == other.key)
    }

    /// The spelling of a folder read into its parts.
    fn from_parts(system: System, parts: &Parts) -> Self {
        let text = match system {
            System::Windows => parts.windows_text(),
            System::MacOs | System::Linux => parts.unix_text(),
        };
        let key = match (system, &parts.start) {
            (System::Linux, _) => text.clone(),
            (
                System::Windows,
                Start::Unc {
                    server: Some(server),
                    share: Some(_),
                },
            ) if server == WSL => text.clone(),
            (System::Windows | System::MacOs, _) => lower(&text),
        };
        Self { system, text, key }
    }
}

/// Where a folder starts, before its names.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Start {
    /// Nowhere that the text says: the folder is relative.
    Relative,
    /// The root: `/` on macOS and Linux, and on Windows `\`, the root of the drive of the current
    /// folder.
    Root,
    /// A drive of Windows, by its letter in upper case: from its root, `C:\`, or where it is not
    /// rooted, `C:`, from the current folder of that drive.
    Drive { letter: char, rooted: bool },
    /// A path of Windows that starts with two separators: the server and the share of a UNC path,
    /// both in lower case, or `?` or `.` and the name of a device. Either may be missing from the
    /// text.
    Unc {
        server: Option<String>,
        share: Option<String>,
    },
}

impl Start {
    /// Whether the folder is relative, so that a `..` at its start stays and its first name is the
    /// last folder above it.
    fn is_relative(&self) -> bool {
        matches!(self, Self::Relative | Self::Drive { rooted: false, .. })
    }
}

/// A folder read into where it starts and the names below that, by the rules of its system.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Parts {
    start: Start,
    names: Vec<String>,
}

impl Parts {
    /// The parts of a text by the rules of a system.
    fn read(system: System, text: &str) -> Self {
        match system {
            System::Windows => windows(text),
            System::MacOs => macos(unix(text)),
            System::Linux => unix(text),
        }
    }

    /// The text of the parts of a folder of Windows.
    fn windows_text(&self) -> String {
        let names = self.names.join("\\");
        match &self.start {
            // A first name that would read as a drive keeps the folder relative behind `.\`.
            Start::Relative
                if self
                    .names
                    .first()
                    .is_some_and(|first| drive(first).is_some()) =>
            {
                format!(".\\{names}")
            }
            Start::Relative => names,
            Start::Root => format!("\\{names}"),
            Start::Drive {
                letter,
                rooted: true,
            } => format!("{letter}:\\{names}"),
            Start::Drive {
                letter,
                rooted: false,
            } => format!("{letter}:{names}"),
            Start::Unc { server, share } => {
                let parts: Vec<&str> = server
                    .iter()
                    .chain(share)
                    .chain(&self.names)
                    .map(String::as_str)
                    .collect();
                format!("\\\\{}", parts.join("\\"))
            }
        }
    }

    /// The text of the parts of a folder of macOS or Linux.
    fn unix_text(&self) -> String {
        let names = self.names.join("/");
        match self.start {
            Start::Root => format!("/{names}"),
            _ => names,
        }
    }
}

/// The parts of a folder of macOS or Linux: separators in a row are one, a separator at the end is
/// dropped, `.` is dropped and `..` stays.
fn unix(text: &str) -> Parts {
    Parts {
        start: if text.starts_with('/') {
            Start::Root
        } else {
            Start::Relative
        },
        names: text
            .split('/')
            .filter(|name| !name.is_empty() && *name != ".")
            .map(str::to_owned)
            .collect(),
    }
}

/// The parts of a folder of macOS: those of [`unix`], with the data volume taken away before a
/// firmlinked folder, and `/var`, `/tmp` and `/etc` under `/private`. Neither rule gives what the
/// other reads, so each applies once.
fn macos(mut parts: Parts) -> Parts {
    if parts.start != Start::Root {
        return parts;
    }
    let names = &mut parts.names;
    let on_data = names.len() > DATA_VOLUME.len()
        && names
            .iter()
            .zip(DATA_VOLUME)
            .all(|(name, data)| name.eq_ignore_ascii_case(data));
    if on_data
        && FIRMLINKED
            .iter()
            .any(|linked| leads(&names[DATA_VOLUME.len()..], linked))
    {
        names.drain(..DATA_VOLUME.len());
    }
    if names.first().is_some_and(|first| {
        UNDER_PRIVATE
            .iter()
            .any(|name| first.eq_ignore_ascii_case(name))
    }) {
        names.insert(0, "private".to_owned());
    }
    parts
}

/// Whether the names start with those of a folder, in any case.
fn leads(names: &[String], folder: &str) -> bool {
    let wanted: Vec<&str> = folder.split('/').filter(|name| !name.is_empty()).collect();
    names.len() >= wanted.len()
        && names
            .iter()
            .zip(&wanted)
            .all(|(name, wanted)| name.eq_ignore_ascii_case(wanted))
}

/// The parts of a folder of Windows, by the rules of the module doc.
fn windows(text: &str) -> Parts {
    // The forms of Cygwin and of Git Bash, read on the text as it came, with its forward slashes.
    if let Some((letter, rest)) = text
        .strip_prefix("/cygdrive/")
        .and_then(letter_then)
        .or_else(|| text.strip_prefix('/').and_then(letter_then))
    {
        return Parts {
            start: Start::Drive {
                letter,
                rooted: true,
            },
            names: clean(rest.split(['/', '\\']), true),
        };
    }
    let text = text.replace('/', "\\");
    if let Some(rest) = text.strip_prefix("\\\\") {
        return unc(rest.split('\\').filter(|name| !name.is_empty()).collect());
    }
    if let Some((letter, rest)) = drive(&text) {
        let rooted = rest.starts_with('\\');
        return Parts {
            start: Start::Drive { letter, rooted },
            names: clean(rest.split('\\'), rooted),
        };
    }
    let rooted = text.starts_with('\\');
    Parts {
        start: if rooted { Start::Root } else { Start::Relative },
        names: clean(text.split('\\'), rooted),
    }
}

/// The parts of a path of Windows that started with two separators, from the names after them:
/// a server and a share, read in lower case, then names. `?` or `.` before a drive is that drive,
/// and before `UNC` the path that follows; the administrative share of the node itself is its
/// drive; and `wsl$` is `wsl.localhost`. The server and the share are read in lower case before
/// they are compared, so that the spelling, whose server and share are in lower case, reads the
/// same.
fn unc(names: Vec<&str>) -> Parts {
    let mut names = names.into_iter();
    loop {
        let Some(server) = names.next().map(lower) else {
            return Parts {
                start: Start::Unc {
                    server: None,
                    share: None,
                },
                names: Vec::new(),
            };
        };
        let share = names.next().map(lower);
        let mut letter = None;
        if server == "?" || server == "." {
            if share.as_deref() == Some("unc") {
                continue;
            }
            letter = share
                .as_deref()
                .and_then(drive)
                .and_then(|(letter, rest)| rest.is_empty().then_some(letter));
        }
        let server = if server == WSL_BEFORE {
            WSL.to_owned()
        } else {
            server
        };
        if LOOPBACK.contains(&server.as_str()) {
            letter = share.as_deref().and_then(administrative);
        }
        let start = match letter {
            Some(letter) => Start::Drive {
                letter,
                rooted: true,
            },
            None => Start::Unc {
                server: Some(server),
                share,
            },
        };
        return Parts {
            start,
            names: clean(names, true),
        };
    }
}

/// The names of a folder of Windows, with `.` dropped and each `..` taking away the name before
/// it. A `..` at the root is dropped, and one at the start of a relative folder stays.
fn clean<'a>(names: impl IntoIterator<Item = &'a str>, rooted: bool) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        match name {
            "" | "." => {}
            ".." if kept.last().is_some_and(|last| last != "..") => {
                kept.pop();
            }
            ".." if rooted => {}
            _ => kept.push(name.to_owned()),
        }
    }
    kept
}

/// The drive that a text of Windows starts with, in upper case, and the text after its colon.
fn drive(text: &str) -> Option<(char, &str)> {
    let mut chars = text.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    (chars.next() == Some(':')).then(|| (letter.to_ascii_uppercase(), &text[2..]))
}

/// The drive of the forms of Git Bash and Cygwin: one letter, then `/` or the end, with the text
/// from that `/`.
fn letter_then(text: &str) -> Option<(char, &str)> {
    let letter = text.chars().next().filter(char::is_ascii_alphabetic)?;
    let rest = &text[1..];
    (rest.is_empty() || rest.starts_with('/')).then(|| (letter.to_ascii_uppercase(), rest))
}

/// The drive of an administrative share, one letter and `$`, in upper case.
fn administrative(share: &str) -> Option<char> {
    match share.as_bytes() {
        [letter, b'$'] if letter.is_ascii_alphabetic() => {
            Some(char::from(*letter).to_ascii_uppercase())
        }
        _ => None,
    }
}

/// The text in lower case: the lower case of each character by Unicode, read alone.
fn lower(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;
    use crate::strategy::{self, config};

    /// Where a spelling is made.
    const RULES: &str = "Spelling::of in crates/hive-core/src/place/mod.rs";

    fn spelt(system: System, folder: &str) -> Spelling {
        Spelling::of(system, &Folder::new(folder).unwrap())
    }

    fn text_of(system: System, folder: &str) -> String {
        spelt(system, folder).text().to_owned()
    }

    fn key_of(system: System, folder: &str) -> String {
        spelt(system, folder).key().to_owned()
    }

    /// The texts of the spellings of the folders above a folder, nearest first.
    fn above(system: System, folder: &str) -> Vec<String> {
        spelt(system, folder)
            .ancestors()
            .iter()
            .map(|above| above.text().to_owned())
            .collect()
    }

    /// The systems, by whose rules each drawn folder is spelled.
    const SYSTEMS: [System; 3] = [System::Windows, System::MacOs, System::Linux];

    /// Text that reads as a folder, of any system or of none: a start that the rules read, each
    /// sort of start as often as another, then names that the rules read, and fewer that they do
    /// not, in either case, behind separators of both kinds, one or more, and at times a separator
    /// at the end.
    fn written() -> impl Strategy<Value = Folder> {
        let start = prop_oneof![
            // Relative, and relative once a `..` took away the names before it.
            select(vec!["", "./", ".\\", "src\\..\\", "a/b/../../"]),
            // A root, a drive, and the forms of Git Bash and Cygwin.
            select(vec![
                "/",
                "\\",
                "C:",
                "c:\\",
                "z:/",
                "/c/",
                "/C",
                "/cygdrive/d/"
            ]),
            // UNC paths and devices.
            select(vec![
                "//",
                "\\\\",
                "\\\\?\\",
                "//./",
                "\\\\.\\",
                "\\\\?\\UNC\\",
                "//?/unc/",
                "\\\\.\\UNC\\",
            ]),
            // The shares of the node itself, and WSL.
            select(vec![
                "\\\\localhost\\",
                "\\\\localhost\\c$\\",
                "\\\\127.0.0.1\\E$",
                "\\\\[::1]\\c$/",
                "\\\\wsl$\\",
                "//WSL.localhost/",
            ]),
            // The folders that macOS links, and a folder of Linux.
            select(vec![
                "/var/",
                "/TMP",
                "/etc/",
                "/private/",
                "/System/Volumes/Data/",
                "/system/volumes/data/",
                "/proc/self/root/",
            ]),
        ];
        let name = prop_oneof![
            2 => select(vec![
                ".",
                "..",
                "c:",
                "C:",
                "\u{212a}:",
                "\u{212a}$",
                "?",
                "UNC",
                "unc",
                "wsl$",
                "localhost",
                "c$",
                "var",
                "private",
                "Users",
                "usr",
                "local",
                "System",
                "Volumes",
                "Data",
            ]),
            1 => select(vec![
                "...",
                "src",
                "Src",
                "SHOP",
                "a b",
                "SHOPFR~1",
                "\u{3a3}",
                "\u{3c2}",
                "\u{130}",
                "cygdrive",
                "127.0.0.1",
            ]),
        ];
        let separator = select(vec!["/", "\\", "//", "\\\\", "/\\"]);
        (
            start,
            proptest::collection::vec((name, separator), 0..8),
            any::<bool>(),
        )
            .prop_filter_map("a folder", |(start, names, end)| {
                let mut text = start.to_owned();
                for (at, (name, separator)) in names.iter().enumerate() {
                    if at > 0 {
                        text.push_str(separator);
                    }
                    text.push_str(name);
                }
                if end && let Some((_, separator)) = names.last() {
                    text.push_str(separator);
                }
                Folder::new(text).ok()
            })
    }

    /// Any folder: as [`written`] writes it, as a system spells it, or any text. The tests of
    /// [`reach`] draw it as well.
    pub(super) fn any_folder() -> impl Strategy<Value = Folder> {
        prop_oneof![
            6 => written(),
            1 => strategy::folder(),
            1 => strategy::reported_text().prop_filter_map("a folder", |text| Folder::new(text).ok()),
        ]
    }

    proptest! {
        #![proptest_config(config())]

        /// The spelling of a spelling is itself, with its key, on every system.
        #[test]
        fn a_spelling_of_a_spelling_is_itself(folder in any_folder()) {
            for system in SYSTEMS {
                let spelling = Spelling::of(system, &folder);
                if let Ok(again) = spelling.folder() {
                    prop_assert_eq!(
                        Spelling::of(system, &again),
                        spelling.clone(),
                        "from {:?} on {:?}: {}",
                        folder,
                        system,
                        RULES
                    );
                }
            }
        }

        /// The folders above a folder are spellings, the first of them the folder itself, and
        /// the folder is within each of them, on every system.
        #[test]
        fn a_folder_is_within_each_folder_above_it(folder in any_folder()) {
            for system in SYSTEMS {
                let spelling = Spelling::of(system, &folder);
                let ancestors = spelling.ancestors();
                prop_assert_eq!(ancestors.first(), Some(&spelling), "from {:?}", folder);
                for above in &ancestors {
                    prop_assert!(spelling.is_within(above), "{:?} within {:?}", spelling, above);
                    if let Ok(again) = above.folder() {
                        prop_assert_eq!(&Spelling::of(system, &again), above, "from {:?}", folder);
                    }
                }
            }
        }
    }

    /// The forms that a spelling could read again as another form, each spelled as itself: a
    /// relative folder whose first name reads as a drive once a `..` took away the names before
    /// it, a share that reads as a drive only in lower case, as a sign whose lower case is a
    /// letter, and the prefixes of a device in a row.
    #[test]
    fn a_folder_that_could_read_as_another_form_spells_itself() {
        let windows = System::Windows;
        let forms = [
            ("src\\..\\c:\\shop", ".\\c:\\shop"),
            ("./C:/shop", ".\\C:\\shop"),
            (".\\c:", ".\\c:"),
            ("\\\\?\\\u{212a}:\\shop", "K:\\shop"),
            ("\\\\localhost\\\u{212a}$\\shop", "K:\\shop"),
            ("\\\\?\\UNC\\?\\C:\\shop", "C:\\shop"),
            ("\\\\?\\UNC\\.\\UNC\\Server\\Share", "\\\\server\\share"),
            ("\\\\?\\UNC", "\\\\"),
            ("\\\\?", "\\\\?"),
            ("\\\\?\\?\\C:", "\\\\?\\?\\C:"),
        ];
        for (folder, spelling) in forms {
            let spelt = spelt(windows, folder);
            assert_eq!(spelt.text(), spelling, "{folder}: {RULES}");
            let again = Spelling::of(windows, &spelt.folder().unwrap());
            assert_eq!(again, spelt, "{folder} spelled again: {RULES}");
        }
    }

    /// The server and the share of a UNC path are spelled in lower case, and read in lower case
    /// again when the spelling is spelled, so a spelling is itself only where the lower case of a
    /// lower case is itself: of every character.
    #[test]
    fn the_lower_case_of_a_lower_case_is_itself() {
        let unchanged = |c: char| {
            let once: String = c.to_lowercase().collect();
            lower(&once) == once
        };
        let changed: Vec<char> = (0..=u32::from(char::MAX))
            .filter_map(char::from_u32)
            .filter(|c| !unchanged(*c))
            .collect();
        assert_eq!(changed, Vec::<char>::new());
    }

    #[test]
    fn windows_reads_each_form_of_a_drive_as_the_drive() {
        let windows = System::Windows;
        let forms = [
            "C:\\src\\shopfront",
            "c:\\src\\shopfront",
            "C:/src/shopfront",
            "c:/src/shopfront/",
            "C:\\src\\shopfront\\",
            "C:\\\\src\\\\\\shopfront",
            "C:\\src\\.\\shopfront",
            "C:\\src\\gone\\..\\shopfront",
            "C:\\..\\src\\shopfront",
            "\\\\?\\C:\\src\\shopfront",
            "\\\\.\\C:\\src\\shopfront",
            "//?/c:/src/shopfront",
            "\\\\localhost\\c$\\src\\shopfront",
            "\\\\LOCALHOST\\C$\\src\\shopfront",
            "\\\\127.0.0.1\\c$\\src\\shopfront",
            "\\\\[::1]\\c$\\src\\shopfront",
            "\\\\?\\UNC\\localhost\\c$\\src\\shopfront",
            "\\\\?\\UNC\\127.0.0.1\\c$\\src\\shopfront",
            "\\\\.\\UNC\\localhost\\c$\\src\\shopfront",
            "/c/src/shopfront",
            "/C/src/shopfront/",
            "/cygdrive/c/src/shopfront",
        ];
        for form in forms {
            assert_eq!(
                text_of(windows, form),
                "C:\\src\\shopfront",
                "{form} is the drive: {RULES}"
            );
            assert_eq!(key_of(windows, form), "c:\\src\\shopfront", "{form}");
        }
        // Names in another case are another spelling, with the key of the drive's.
        assert_eq!(text_of(windows, "C:\\SRC\\ShopFront"), "C:\\SRC\\ShopFront");
        assert_eq!(key_of(windows, "C:\\SRC\\ShopFront"), "c:\\src\\shopfront");
        // The root of a drive keeps its separator, and each form of the root is it.
        for root in [
            "C:\\",
            "c:/",
            "C:\\..",
            "C:\\.\\",
            "\\\\?\\C:\\",
            "\\\\?\\C:",
            "\\\\localhost\\c$",
            "\\\\localhost\\c$\\",
            "/c",
            "/c/",
            "/cygdrive/c",
        ] {
            assert_eq!(
                text_of(windows, root),
                "C:\\",
                "{root} is the root of the drive"
            );
        }
        // A drive without its root stays relative to the current folder of the drive, and a
        // folder without a drive stays at the root of the current drive, or relative.
        let unrooted = [
            ("c:", "C:"),
            ("c:src\\.\\shop\\", "C:src\\shop"),
            ("C:..\\src", "C:..\\src"),
            ("\\src\\shop", "\\src\\shop"),
            ("\\..\\src", "\\src"),
            ("src/shop", "src\\shop"),
            ("..\\..\\src", "..\\..\\src"),
            ("src\\..\\..\\shop", "..\\shop"),
            ("src\\..\\c:\\shop", ".\\c:\\shop"),
        ];
        for (folder, spelling) in unrooted {
            assert_eq!(text_of(windows, folder), spelling, "{folder}: {RULES}");
        }
        // What is no drive stays as it is: a path of a server, a share of the node that is no
        // drive, the root of the current drive, a folder of one name at the root, and a device.
        let not_drives = [
            ("\\\\Server\\Share\\src", "\\\\server\\share\\src"),
            ("//server/share/src/", "\\\\server\\share\\src"),
            ("\\\\?\\UNC\\Server\\Share\\Src", "\\\\server\\share\\Src"),
            ("\\\\server\\share\\..\\..", "\\\\server\\share"),
            ("\\\\localhost\\shop\\src", "\\\\localhost\\shop\\src"),
            ("\\\\localhost\\c$x", "\\\\localhost\\c$x"),
            ("\\c\\src", "\\c\\src"),
            ("/c:/src", "\\c:\\src"),
            ("/src/shop", "\\src\\shop"),
            ("/cygdrive", "\\cygdrive"),
            ("\\\\?\\Volume{0A}\\src", "\\\\?\\volume{0a}\\src"),
            ("\\\\.\\pipe\\shop", "\\\\.\\pipe\\shop"),
            ("\\\\", "\\\\"),
            ("\\\\\\server\\share", "\\\\server\\share"),
        ];
        for (folder, spelling) in not_drives {
            assert_eq!(text_of(windows, folder), spelling, "{folder}: {RULES}");
        }
        assert_ne!(
            key_of(windows, "\\\\server\\c$\\src"),
            key_of(windows, "C:\\src"),
            "the administrative share of another node is not the drive"
        );
    }

    #[test]
    fn the_case_below_a_distribution_of_wsl_is_kept() {
        let windows = System::Windows;
        let spelling = "\\\\wsl.localhost\\cedar\\home\\Dev\\Shop";
        for form in [
            "\\\\wsl$\\Cedar\\home\\Dev\\Shop",
            "\\\\WSL$\\cedar\\home\\Dev\\Shop\\",
            "//wsl.localhost/Cedar/home/Dev/Shop",
            "\\\\WSL.LOCALHOST\\CEDAR\\home\\.\\Dev\\Shop",
            "\\\\?\\UNC\\wsl$\\Cedar\\home\\Dev\\Shop",
            "\\\\.\\UNC\\wsl.localhost\\Cedar\\home\\gone\\..\\Dev\\Shop",
        ] {
            assert_eq!(text_of(windows, form), spelling, "{form}: {RULES}");
            assert_eq!(
                key_of(windows, form),
                spelling,
                "{form}: the key keeps the case below the distribution: {RULES}"
            );
        }
        assert_ne!(
            key_of(windows, "\\\\wsl.localhost\\cedar\\home\\dev\\shop"),
            key_of(windows, spelling),
            "two names of a distribution that differ in case are two folders"
        );
        // Above the distribution, and on any other server, the key has no case.
        assert_eq!(key_of(windows, "\\\\WSL$"), "\\\\wsl.localhost");
        assert_eq!(
            key_of(windows, "\\\\server\\share\\Dev"),
            "\\\\server\\share\\dev"
        );
    }

    #[test]
    fn macos_spells_var_tmp_and_etc_under_private() {
        let macos = System::MacOs;
        let spellings = [
            ("/var/folders/ab/T/shop", "/private/var/folders/ab/T/shop"),
            ("/var", "/private/var"),
            ("/tmp/", "/private/tmp"),
            ("/etc/ssh", "/private/etc/ssh"),
            ("//var/./folders//", "/private/var/folders"),
            ("/var/../shop", "/private/var/../shop"),
            ("/VAR/Folders", "/private/VAR/Folders"),
            ("/private/var/folders", "/private/var/folders"),
            ("/private/tmp", "/private/tmp"),
        ];
        for (folder, spelling) in spellings {
            assert_eq!(text_of(macos, folder), spelling, "{folder}: {RULES}");
        }
        assert_eq!(
            key_of(macos, "/VAR/Folders/AB"),
            key_of(macos, "/private/var/folders/ab"),
            "the key has no case"
        );
        // Elsewhere the rule does not apply: below the root, relative, another name, or Linux.
        for folder in ["/Users/dev/var", "var/folders", "/variable/x", "/vars", "/"] {
            assert_eq!(text_of(macos, folder), folder, "{folder}: {RULES}");
        }
        assert_eq!(text_of(System::Linux, "/var/x"), "/var/x");
    }

    #[test]
    fn macos_takes_away_the_data_volume_before_a_firmlinked_folder() {
        let macos = System::MacOs;
        let spellings = [
            ("/System/Volumes/Data/Users/dev/shop", "/Users/dev/shop"),
            ("/System/Volumes/Data/Users", "/Users"),
            ("/System/Volumes/Data/Applications", "/Applications"),
            ("/System/Volumes/Data/Library/x", "/Library/x"),
            ("/System/Volumes/Data/Volumes/Disk", "/Volumes/Disk"),
            ("/System/Volumes/Data/cores", "/cores"),
            ("/System/Volumes/Data/opt/shop", "/opt/shop"),
            ("/System/Volumes/Data/private/var/x", "/private/var/x"),
            ("/System/Volumes/Data/usr/local/src", "/usr/local/src"),
            ("/system/volumes/data/USERS/dev", "/USERS/dev"),
            ("//System//Volumes/./Data/Users/", "/Users"),
        ];
        for (folder, spelling) in spellings {
            assert_eq!(text_of(macos, folder), spelling, "{folder}: {RULES}");
        }
        // A folder of the data volume that no firmlink reaches stays below it, and so does the
        // data volume itself.
        for folder in [
            "/System/Volumes/Data",
            "/System/Volumes/Data/usr/bin",
            "/System/Volumes/Data/usr",
            "/System/Volumes/Data/Usersx",
            "/System/Volumes/Data/var/x",
            "/System/Volumes/Data/System/Volumes/Data/Users",
            "/System/Volumes/Preboot/Users",
            "/Volumes/Data/Users",
        ] {
            assert_eq!(text_of(macos, folder), folder, "{folder}: {RULES}");
        }
        assert_eq!(
            text_of(System::Linux, "/System/Volumes/Data/Users"),
            "/System/Volumes/Data/Users"
        );
    }

    #[test]
    fn linux_keeps_a_parent_and_the_case() {
        let linux = System::Linux;
        let spellings = [
            ("/home/dev/Src/../Shop", "/home/dev/Src/../Shop"),
            ("/home/dev//src/./shop/", "/home/dev/src/shop"),
            ("/..", "/.."),
            ("//", "/"),
            ("/./", "/"),
            ("src/../shop", "src/../shop"),
            ("./src/", "src"),
            ("/srv/a\\b", "/srv/a\\b"),
            ("/proc/self/root/srv/shop", "/proc/self/root/srv/shop"),
        ];
        for (folder, spelling) in spellings {
            assert_eq!(text_of(linux, folder), spelling, "{folder}: {RULES}");
            assert_eq!(key_of(linux, folder), spelling, "the key is the spelling");
        }
        assert_ne!(
            key_of(linux, "/home/dev/Shop"),
            key_of(linux, "/home/dev/shop")
        );
        assert_eq!(
            spelt(linux, ".").folder(),
            Err(FolderError::Empty),
            "a relative folder of `.` alone is spelled as no folder"
        );
    }

    #[test]
    fn ancestors_go_from_the_nearest_to_the_root() {
        let cases: [(System, &str, &[&str]); 15] = [
            (
                System::Windows,
                "c:/src/shop/",
                &["C:\\src\\shop", "C:\\src", "C:\\"],
            ),
            (System::Windows, "C:\\", &["C:\\"]),
            (
                System::Windows,
                "\\\\Server\\Share\\src\\shop",
                &[
                    "\\\\server\\share\\src\\shop",
                    "\\\\server\\share\\src",
                    "\\\\server\\share",
                ],
            ),
            (
                System::Windows,
                "\\\\wsl$\\Cedar\\home\\Dev",
                &[
                    "\\\\wsl.localhost\\cedar\\home\\Dev",
                    "\\\\wsl.localhost\\cedar\\home",
                    "\\\\wsl.localhost\\cedar",
                ],
            ),
            (
                System::Windows,
                "\\src\\shop",
                &["\\src\\shop", "\\src", "\\"],
            ),
            (System::Windows, "src\\shop", &["src\\shop", "src"]),
            (System::Windows, "C:src\\shop", &["C:src\\shop", "C:src"]),
            (
                System::Windows,
                "src\\..\\c:\\shop",
                &[".\\c:\\shop", ".\\c:"],
            ),
            (System::Linux, "/srv/shop/", &["/srv/shop", "/srv", "/"]),
            (System::Linux, "../shop", &["../shop"]),
            (
                System::Linux,
                "/home/dev/src/proj/../other",
                &["/home/dev/src/proj/../other"],
            ),
            (
                System::MacOs,
                "/Users/dev/src/proj/../other/",
                &["/Users/dev/src/proj/../other"],
            ),
            (
                System::Windows,
                "C:\\Users\\dev\\src\\proj\\..\\other",
                &[
                    "C:\\Users\\dev\\src\\other",
                    "C:\\Users\\dev\\src",
                    "C:\\Users\\dev",
                    "C:\\Users",
                    "C:\\",
                ],
            ),
            (
                System::MacOs,
                "/var/folders/x",
                &[
                    "/private/var/folders/x",
                    "/private/var/folders",
                    "/private/var",
                    "/private",
                    "/",
                ],
            ),
            (System::MacOs, "/", &["/"]),
        ];
        for (system, folder, expected) in cases {
            assert_eq!(
                above(system, folder),
                expected,
                "{folder}: Spelling::ancestors in crates/hive-core/src/place/mod.rs"
            );
        }
    }

    #[test]
    fn a_folder_is_within_the_folders_above_it_by_their_keys() {
        let windows = |text| spelt(System::Windows, text);
        let shop = windows("C:\\Src\\Shop");
        for above in ["c:/src/", "C:\\", "C:\\SRC\\SHOP", "\\\\?\\c:\\src"] {
            assert!(shop.is_within(&windows(above)), "{above}");
        }
        for not_above in [
            "C:\\Sr",
            "C:\\Src\\Shop\\x",
            "D:\\Src",
            "\\Src",
            "C:Src",
            "\\\\server\\share",
        ] {
            assert!(!shop.is_within(&windows(not_above)), "{not_above}");
        }
        let share = windows("\\\\server\\share\\src");
        assert!(share.is_within(&windows("\\\\server\\share")));
        assert!(
            !share.is_within(&windows("\\\\server")),
            "a share is within no server"
        );
        let linux = |text| spelt(System::Linux, text);
        assert!(linux("/srv/Shop").is_within(&linux("/srv")));
        assert!(!linux("/srv/Shop").is_within(&linux("/srv/shop")));
        assert!(!linux("/srv2").is_within(&linux("/srv")));
        assert!(
            !linux("/srv/shop/../next").is_within(&linux("/srv/shop")),
            "a spelling of Linux that holds .. is within no folder above it by its text"
        );
        assert!(!linux("/srv/shop/../next").is_within(&linux("/srv")));
        assert!(linux("/srv/shop/../next").is_within(&linux("/srv/shop/../next/")));
        let macos = |text| spelt(System::MacOs, text);
        assert!(macos("/var/x").is_within(&macos("/PRIVATE/VAR")));
        assert!(
            !linux("/srv/x").is_within(&macos("/srv")),
            "a folder of one system is within no folder of another"
        );
    }
}
