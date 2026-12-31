//! The one file that the person allows of those that a rule of [`PATHS`] keeps from a session: the settings of the
//! tests of a project under the name `.env.test`, which hold no secret.
//!
//! Which files the person allowed, and in which project, is said by whoever judges a call ([`Lifted`]). Here stands
//! what such a file is, and how a call has to name it:
//!
//! - **One path is one file.** It is the whole path as the system spells it. It holds no sign with which a shell or a
//!   search writes several files, a variable or another folder, so it can stand for nothing but itself.
//! - **A call names it letter for letter.** Two systems take other letters for the same file, and a short name, a
//!   stream, a point behind a name and the way in which Git Bash writes a drive lead to it or to another one, by who
//!   reads them. So none of these is the path. On Windows a slash is a backslash, since each reader takes it for one.
//! - **Two tools are given it, by the one member that holds their path** ([`GIVEN`]), and no command. What a command
//!   shows goes by its folder, its quotes, the streams of PowerShell and the history of `git`, a tool of a connector
//!   may read on another machine, and nobody knows yet what a tool of a later harness does with a path. So they are
//!   refused as before.
//! - **Four rules can be lifted and no other** ([`LIFTED`]): those on the files that a project holds itself. A path that
//!   the person denies themselves goes before.
//! - **It lies where a project lies.** Programs keep what opens them under the same four names, in folders of their own:
//!   `.gnupg/private-keys-v1.d/AB12.key`, `.hive/sanitizer.key`, `/etc/ssl/private/shop.key`. So no file can be allowed
//!   below a folder that begins with a point, but for the worktrees that harnesses make there, below one in which a
//!   system and its programs are known to keep their settings ([`OF_A_SYSTEM`]), or in the home folder of a person itself.
//!   Nobody has a whole list of these. What is not on it still takes the yes of the person, and lies in the checkout of
//!   the session that reads it.

use core::fmt;
use core::ops::RangeInclusive;
use std::str::FromStr;
use std::sync::OnceLock;

use super::paths::{DeniedPath, Written};
use super::{holds_no_secret, shipped};

/// The rules of [`PATHS`](super::PATHS) of whose files the person can allow one.
pub const LIFTED: [&str; 4] = ["**/.env", "**/.env.*", "**/*.key", "**/*.pem"];

/// The tools of a harness that are given an allowed file, each with the member of its input that holds the path. A tool
/// that a later harness brings is given none until it stands here.
pub const GIVEN: [(&str, &str); 2] = [("Read", "file_path"), ("Grep", "path")];

/// The folders at the root of a system, or of a drive, in which it and its programs keep their settings, in small
/// letters. What lies below `/dev`, `/net` and `/proc` is said by a device, by another machine or by the process that
/// asks. Some programs make a folder of their own there, for keys and what else they need.
const OF_A_SYSTEM: [&str; 25] = [
    "applications",
    "bin",
    "boot",
    "certbot",
    "dev",
    "etc",
    "lib",
    "lib64",
    "library",
    "net",
    "opt",
    "proc",
    "program files",
    "program files (x86)",
    "programdata",
    "root",
    "run",
    "sbin",
    "snap",
    "sys",
    "system",
    "usr",
    "var",
    "windows",
    "xampp",
];

/// The most bytes of the path of a file that is allowed.
pub const ALLOWED_MOST: usize = 1024;

/// The signs that a name can hold beside letters and digits. No shell and no search reads one of them within a path
/// as anything but itself.
const SIGNS: [char; 9] = [' ', '-', '_', '.', '@', '+', '=', '(', ')'];

/// The letters beyond a to z that a name can hold, by the parts of Unicode in which they stand: Latin with its marks,
/// Greek, Cyrillic, Armenian, Georgian, the scripts of Japan and Korea, and Han.
///
/// Of each of them holds what the person who reads the path relies on. It is shown, and it is written from left to right,
/// so the folders are shown in the order in which they lie in each other. And no form of Unicode writes it as another
/// letter, nor two of them as one: NFC and NFKC leave each text of them as it is. Else a program that brings a path into
/// one of these forms would open another file than the one that was allowed. What stands in no part here is not known to
/// be so.
///
/// Letters of two scripts can look alike all the same, as the `a` of Latin and that of Cyrillic do. So whoever asks the
/// person names those beyond a to z.
const LETTERS: [RangeInclusive<char>; 27] = [
    '\u{c0}'..='\u{131}',
    '\u{134}'..='\u{13e}',
    '\u{141}'..='\u{148}',
    '\u{14a}'..='\u{17e}',
    '\u{180}'..='\u{1c3}',
    '\u{1cd}'..='\u{1f0}',
    '\u{1f4}'..='\u{2af}',
    '\u{386}'..='\u{3cf}',
    '\u{400}'..='\u{52f}',
    '\u{531}'..='\u{586}',
    '\u{10d0}'..='\u{10fa}',
    '\u{1e00}'..='\u{1e99}',
    '\u{1e9c}'..='\u{1eff}',
    '\u{2c60}'..='\u{2c7b}',
    '\u{2c7e}'..='\u{2c7f}',
    '\u{3005}'..='\u{3007}',
    '\u{3041}'..='\u{3096}',
    '\u{309d}'..='\u{309e}',
    '\u{30a1}'..='\u{30fa}',
    '\u{30fc}'..='\u{30fe}',
    '\u{3400}'..='\u{4dbf}',
    '\u{4e00}'..='\u{9fff}',
    '\u{ac00}'..='\u{d7a3}',
    '\u{20000}'..='\u{2a6df}',
    '\u{2a700}'..='\u{2ebe0}',
    '\u{2ceb0}'..='\u{2ee5d}',
    '\u{30000}'..='\u{323af}',
];

/// Whether a name can hold `sign`.
fn is_of_a_name(sign: char) -> bool {
    let is_a_letter = || LETTERS.iter().any(|part| part.contains(&sign));
    SIGNS.contains(&sign) || sign.is_ascii_alphanumeric() || is_a_letter() && sign.is_alphanumeric()
}

/// The whole path of one file, which a rule of [`LIFTED`] keeps from a session.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct AllowedPath(String);

/// Why a text is no path of a file that the person can allow.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NotAllowed {
    /// It is longer than [`ALLOWED_MOST`].
    Length,
    /// It does not begin at the root, or on Windows at a drive.
    Whole,
    /// It holds a sign that can stand for something else.
    Sign,
    /// It holds this letter, or this sign beyond a to z, which is not among [`LETTERS`].
    Letter(char),
    /// It holds an empty name, `.` or `..`, or one that ends with a point or a blank or holds two blanks in a row.
    Name,
    /// This rule keeps it, and it is none of those that can be lifted.
    Stays(DeniedPath),
    /// It lies below this folder, which begins with a point, and in no worktree there.
    Below(String),
    /// It lies below this folder, in which the system and its programs keep their settings.
    System(String),
    /// It lies in the home folder of a person itself.
    Home,
    /// No rule keeps it, so nothing is there to allow.
    Passes,
}

impl fmt::Display for NotAllowed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length => write!(f, "a path is {ALLOWED_MOST} bytes long at the most"),
            Self::Whole => f.write_str(
                "it is the whole path of one file, from the root on, or on Windows from its drive on, with a big letter and with \
                 backslashes, as in `C:\\work\\shop\\.env.test`",
            ),
            Self::Sign => f.write_str(
                "it names one file, by letters, digits, blanks and `-_.@+=()` alone, since another sign can stand for \
                 several files or for another one",
            ),
            // By its number, since it is one that may not be shown as it is read.
            Self::Letter(letter) => write!(
                f,
                "it holds the letter U+{:04X}. Who is asked reads the path, so its letters beyond a to z are those of scripts \
                 of which Hive knows that each is shown and is written in one way alone: Latin with its marks, Greek, Cyrillic, Armenian, Georgian, those of Japan and Korea, and Han. A letter whose mark stands \
                 behind it as a sign of its own is none of these, nor is a syllable in its parts, and macOS can give back a name so. \
                 What helps is to make the file or the folder anew under a name in which each letter is typed as one sign, or \
                 under one without such a letter",
                u32::from(*letter)
            ),
            Self::Name => f.write_str(
                "it holds no empty name, no `.` and no `..`, and no name that ends with a point or a blank or holds two blanks \
                 in a row",
            ),
            Self::Stays(rule) => write!(
                f,
                "the rule `{}` keeps this file from every session, and nobody can lift it: only a file that {} names, \
                 and no other rule, can be allowed",
                rule.as_str(),
                LIFTED.map(|rule| format!("`{rule}`")).join(", ")
            ),
            Self::Below(folder) => write!(
                f,
                "it lies below the folder `{folder}`. In a folder that begins with a point programs keep what opens them, so \
                 nobody can allow a file there, but in a worktree below `.worktrees` or `.claude/worktrees`"
            ),
            Self::System(folder) => write!(
                f,
                "it lies below the folder `{folder}`, in which the system and its programs keep their settings and what \
                 opens them, so nobody can allow a file there"
            ),
            Self::Home => f.write_str(
                "it lies in the home folder of a person itself, where programs look for what opens them, so nobody can allow \
                 it. A file of a project lies in the folder of the project",
            ),
            Self::Passes => {
                f.write_str("no rule of the sanitizer keeps this file from a session, so nothing is there to allow")
            }
        }
    }
}

impl std::error::Error for NotAllowed {}

impl FromStr for AllowedPath {
    type Err = NotAllowed;

    fn from_str(text: &str) -> Result<Self, NotAllowed> {
        if text.len() > ALLOWED_MOST {
            return Err(NotAllowed::Length);
        }
        let below = below_the_root(text).ok_or(NotAllowed::Whole)?;
        let parts = if text.starts_with('/') { '/' } else { '\\' };
        let names: Vec<&str> = below.split(parts).collect();
        for name in &names {
            if let Some(sign) = name.chars().find(|sign| !is_of_a_name(*sign)) {
                return Err(if sign.is_ascii() {
                    NotAllowed::Sign
                } else {
                    NotAllowed::Letter(sign)
                });
            }
            // A page shows two blanks as one.
            if name.is_empty() || name.ends_with(['.', ' ']) || name.contains("  ") {
                return Err(NotAllowed::Name);
            }
        }
        let written = Written::of(text).ok_or(NotAllowed::Length)?;
        if let Some(why) = lies_beside_projects(&names) {
            return Err(why);
        }
        let mut kept = rules()
            .iter()
            .filter(|rule| rule.names(&written))
            .peekable();
        if kept.peek().is_none() || holds_no_secret(&written) {
            return Err(NotAllowed::Passes);
        }
        match kept.find(|rule| !can_be_lifted(rule)) {
            Some(rule) => Err(NotAllowed::Stays(rule.clone())),
            None => Ok(Self(text.to_owned())),
        }
    }
}

impl AllowedPath {
    /// The path as it is written.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The rule that keeps it from a session, the first of them.
    pub fn rule(&self) -> &'static str {
        let written = Written::of(&self.0);
        let names = |rule: &&DeniedPath| written.as_ref().is_some_and(|path| rule.names(path));
        rules().iter().find(names).map_or("", DeniedPath::as_str)
    }

    /// Whether `text` is this path, letter for letter.
    pub(super) fn is(&self, text: &str) -> bool {
        if self.0.starts_with('/') {
            return self.0 == text;
        }
        let signs = text
            .chars()
            .map(|sign| if sign == '/' { '\\' } else { sign });
        signs.eq(self.0.chars())
    }

    /// Whether `rule` names it.
    pub(super) fn is_kept_by(&self, rule: &DeniedPath) -> bool {
        Written::of(&self.0).is_some_and(|path| rule.names(&path))
    }
}

/// What of `text` stands behind the root, or on Windows behind a drive in a capital letter, or `None` where it begins
/// with neither. A share begins with neither, since another machine says what lies there.
fn below_the_root(text: &str) -> Option<&str> {
    text.strip_prefix('/').or_else(|| {
        let below = text.strip_prefix(|drive: char| drive.is_ascii_uppercase())?;
        below.strip_prefix(":\\")
    })
}

/// Why no file can be allowed where the one of these names lies, or `None` where a project can lie. A folder counts in
/// any case, since two of the three systems take it so.
fn lies_beside_projects(names: &[&str]) -> Option<NotAllowed> {
    let small: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let small: Vec<&str> = small.iter().map(String::as_str).collect();
    let (_, folders) = small.split_last()?;
    // Behind a folder, so not a file that lies in the folder of the worktrees itself.
    let is_of_worktrees = |behind: &[&str]| {
        matches!(
            behind,
            [".worktrees", _, ..] | [".claude", "worktrees", _, ..]
        )
    };
    let below = (0..folders.len())
        .find(|&at| folders[at].starts_with('.') && !is_of_worktrees(&folders[at..]));
    if let Some(at) = below {
        return Some(NotAllowed::Below(names[at].to_owned()));
    }
    // A drive of Windows as Linux has it, and the folder to which macOS leads `/etc`, `/tmp` and `/var`.
    let at_the_root = match folders {
        ["mnt", drive, behind @ ..] if drive.len() == 1 => behind,
        ["private", behind @ ..] => behind,
        // Where the system itself is one image that nobody writes, Linux leads `/home` there.
        ["var", behind @ ..] if behind.first() == Some(&"home") => behind,
        _ => folders,
    };
    let of_a_system = match at_the_root {
        ["home" | "users", _] => return Some(NotAllowed::Home),
        // A folder in one for what is there for a while, in which checkouts are made too, and one of the pages of a server.
        ["var", "folders", _, _, "t", _, ..]
        | ["users", _, "appdata", "local", "temp", _, ..]
        | ["xampp", "htdocs", _, ..] => None,
        ["users", _, folder @ ("library" | "openvpn"), ..] => Some(folder),
        [first, ..] if OF_A_SYSTEM.contains(first) => Some(first),
        _ => folders.iter().find(|folder| **folder == "appdata"),
    };
    let at = folders
        .iter()
        .position(|folder| Some(folder) == of_a_system)?;
    Some(NotAllowed::System(names[at].to_owned()))
}

/// Whether the person can allow a file that `rule` names.
pub(super) fn can_be_lifted(rule: &DeniedPath) -> bool {
    LIFTED.contains(&rule.as_str())
}

/// The rules that ship with Hive.
fn rules() -> &'static [DeniedPath] {
    static RULES: OnceLock<Vec<DeniedPath>> = OnceLock::new();
    RULES.get_or_init(shipped)
}

/// The files that the person allowed, for one call.
#[derive(Clone, Copy)]
pub struct Lifted<'a> {
    /// Those of the project of the call.
    pub files: &'a [AllowedPath],
    /// Whether one of them stands now where the person allowed it. The answer comes from the disk, so it is asked of the
    /// file that a call names, and of those of its rule where the call is refused, and of no other.
    pub stands: &'a dyn Fn(&AllowedPath) -> bool,
}

impl Lifted<'_> {
    /// No file is allowed.
    pub const NONE: Self = Self {
        files: &[],
        stands: &|_| false,
    };

    /// Whether `text` is the path of one that stands.
    pub(super) fn lets(&self, text: &str) -> bool {
        let named = self.files.iter().find(|file| file.is(text));
        named.is_some_and(|file| (self.stands)(file))
    }

    /// Whether one of them that `rule` keeps is given to a call that names it: `can_be` allowed, and it stands. The disk
    /// is asked of these alone.
    pub(super) fn has_one_of(&self, rule: &DeniedPath, can_be: impl Fn(&str) -> bool) -> bool {
        let mut files = self.files.iter().filter(|file| file.is_kept_by(rule));
        files.any(|file| can_be(file.as_str()) && (self.stands)(file))
    }
}

#[cfg(test)]
mod tests;
