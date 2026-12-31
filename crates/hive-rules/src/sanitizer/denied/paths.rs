//! The paths that no call may read: the files that hold secrets by convention, and those that the person
//! or a project names.
//!
//! A path is named as `**/.env`, `~/.npmrc` or `/etc/shadow`: names between slashes, where `*` stands
//! for any signs of one name and `**` for any names. It is compared with a path as a call writes it,
//! which nobody resolves: no file is asked, and a link that leads to a secret file is not seen. A
//! backslash is a slash, and small and big letters are one, since two of the three systems do not tell
//! them apart. A home is one however it is written: by its sign, by its variable, and by its whole path on each
//! of the three systems. What Windows leaves out behind a name counts for nothing.
//!
//! A call can write a sign for several paths as well ([`written`]).

use core::fmt;
use std::str::FromStr;

/// The most bytes of a path that a file names.
const MOST: usize = 256;

/// The names of a home, as a shell, PowerShell and Windows write it before a path.
const HOMES: [&str; 6] = [
    "~",
    "$home",
    "${home}",
    "%userprofile%",
    "$env:userprofile",
    "${env:userprofile}",
];

/// The files of a home of Hive that hold a token or a key in the clear, by their paths in it: what reaches the daemon,
/// the headers of the export, the key of its hooks, what reaches the keeper of a session, with which a line is sent to
/// that session and it is ended, the settings of a harness as they were before setup and after it, and the key of the
/// encrypted files of the vault. Each stands for a moment under the name of a file beside it, while Hive writes it.
const OF_HIVE: [&str; 14] = [
    "api.json",
    "api.json.new",
    "export.toml",
    "hook-key.json",
    "hook-key.json.new",
    "sessions/*/keeper.json",
    "sessions/*/keeper.json.new",
    "setup/claude/*/after.json",
    "setup/claude/*/after.json.hive-new",
    "setup/claude/*/before.json",
    "setup/claude/*/before.json.hive-new",
    "vault/key.txt",
    "vault/key.txt.*.new",
    "vault/key.txt.new",
];

/// How the text of the rule of such a file begins: the home that the node knows, or one by its name.
const IN_A_HOME: [&str; 2] = ["<home of Hive>/", "**/.hive/"];

/// The variable that names the home of Hive, as a shell, PowerShell and Windows write it before a path.
const HIVE_HOMES: [&str; 5] = [
    "$hive_home",
    "${hive_home}",
    "%hive_home%",
    "$env:hive_home",
    "${env:hive_home}",
];

/// The most bytes of a path whose braces are looked at, and the most paths that they are read as.
const BRACES_MOST: (usize, usize) = (256, 32);

/// Paths that no call may read.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DeniedPath {
    /// The text as it was written, which a refusal names.
    text: String,
    names: Vec<String>,
}

/// Why a text is no path that can be denied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NoPath {
    /// It is empty, or longer than 256 bytes, or holds a sign of control.
    Length,
    /// It begins in no folder: a name alone would hold in one folder, and nobody knows in which.
    Begins,
    /// It names every file.
    Every,
    /// `**` stands beside other signs of one name.
    Stars,
    /// It holds `.` or `..` as a name, or no name between two slashes.
    Name,
}

impl fmt::Display for NoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => "a path is 1 to 256 characters long and holds no sign of control",
            Self::Begins => {
                "a path begins with `**/` for any folder, with `~/` for the home of the person, or at the root"
            }
            Self::Every => "a path that names every file would refuse every read",
            Self::Stars => "`**` stands for whole names, so it stands alone between two slashes",
            Self::Name => "a path holds neither `.` nor `..` nor an empty name",
        })
    }
}

impl std::error::Error for NoPath {}

impl FromStr for DeniedPath {
    type Err = NoPath;

    fn from_str(text: &str) -> Result<Self, NoPath> {
        if text.is_empty() || text.len() > MOST || text.chars().any(char::is_control) {
            return Err(NoPath::Length);
        }
        let (whole, names) = split(text);
        if !whole && names.first().map(String::as_str) != Some("**") {
            return Err(NoPath::Begins);
        }
        if names.iter().any(|name| name.contains("**") && name != "**") {
            return Err(NoPath::Stars);
        }
        if names
            .iter()
            .any(|name| matches!(name.as_str(), "" | "." | ".."))
        {
            return Err(NoPath::Name);
        }
        let below = &names[usize::from(whole)..];
        if below
            .iter()
            .all(|name| name.chars().all(|sign| sign == '*'))
        {
            return Err(NoPath::Every);
        }
        Ok(Self {
            text: text.to_owned(),
            names,
        })
    }
}

impl DeniedPath {
    /// The path as it was written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether it names a file of Hive's own home.
    pub fn is_of_hive(&self) -> bool {
        IN_A_HOME.iter().any(|home| self.text.starts_with(home))
    }

    /// How much a comparison with it takes: its names, and the parts between the signs for any signs.
    pub fn steps(&self) -> usize {
        let stars = self.names.iter().map(|name| name.matches('*').count());
        self.names.len() + stars.sum::<usize>()
    }

    /// Whether it names `path`.
    pub(super) fn names(&self, path: &Written) -> bool {
        // Nearly every path ends in another name, so that is asked first.
        let is_the_last = |name: &String| is(name, path.last());
        if !self.names.last().is_some_and(is_the_last) {
            return false;
        }
        let at_home = |names: &Vec<String>| matches(&self.names, names);
        matches(&self.names, &path.names) || path.at_home.as_ref().is_some_and(at_home)
    }
}

/// The homes of Hive that a node knows, whatever their names are, in which nobody reads [`OF_HIVE`].
#[derive(Clone, Default, Debug)]
pub(super) struct HiveHomes(Vec<Vec<String>>);

/// The folders at the root of macOS that lead to those of the same names under `/private`, as `hive_core::place` has
/// them.
const UNDER_PRIVATE: [&str; 3] = ["var", "tmp", "etc"];

/// The other way in which macOS writes the path of these names: `/private/var/x` for `/var/x`, and the reverse. No
/// other system has a `/private` that leads elsewhere, so there it is a path that nobody writes.
fn across_private(names: &[String]) -> Option<Vec<String>> {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let other = match names[..] {
        ["/", "private", folder, ..] if UNDER_PRIVATE.contains(&folder) => {
            [&["/"], &names[2..]].concat()
        }
        ["/", folder, ..] if UNDER_PRIVATE.contains(&folder) => {
            [&["/", "private"], &names[1..]].concat()
        }
        _ => return None,
    };
    Some(other.into_iter().map(str::to_owned).collect())
}

impl HiveHomes {
    /// The homes at these whole paths, with each way in which a call writes the drive of Windows, and with and
    /// without the folder under which macOS keeps three of its own.
    pub(super) fn at(homes: &[&str]) -> Self {
        let mut all = Vec::new();
        for home in homes {
            // The system gives the path to which links lead with this before the drive.
            let home = home.strip_prefix("\\\\?\\").unwrap_or(home);
            let Some(Written { names, at_home }) = Written::of(home).filter(|_| split(home).0)
            else {
                continue;
            };
            if let Some(drive) = names[0].strip_suffix(':') {
                for before in [&["/"][..], &["/", "mnt"], &["/", "cygdrive"]] {
                    let before = before.iter().copied().chain([drive]).map(str::to_owned);
                    all.push(before.chain(names[1..].iter().cloned()).collect());
                }
                for before in [&["/"][..], &["/", "?"]] {
                    let before = before.iter().copied().map(str::to_owned);
                    all.push(before.chain(names.iter().cloned()).collect());
                }
            }
            all.extend(at_home);
            all.extend(across_private(&names));
            all.push(names);
        }
        if !all.is_empty() {
            all.extend(HIVE_HOMES.map(|home| vec![home.to_owned()]));
        }
        Self(all)
    }

    /// Whether `path` lies in one of them, whatever it names there.
    pub(super) fn hold(&self, path: &Written) -> bool {
        self.0.iter().any(|home| path.names.starts_with(home))
    }

    /// The path of [`OF_HIVE`] by which `path` is denied.
    pub(super) fn denied(&self, path: &Written) -> Option<DeniedPath> {
        let is_in_a_home = |names: &[String], file: &str| {
            let below = file.split('/').count();
            names.len().checked_sub(below).is_some_and(|at| {
                let (home, names) = names.split_at(at);
                file.split('/').zip(names).all(|(of, name)| is(of, name))
                    && self.0.iter().any(|known| known == home)
            })
        };
        let file = (OF_HIVE.iter()).find(|file| is_in_a_home(&path.names, file))?;
        Some(DeniedPath {
            text: format!("{}{file}", IN_A_HOME[0]),
            names: Vec::new(),
        })
    }
}

/// A path as a call writes it.
pub(super) struct Written {
    names: Vec<String>,
    /// The same path from the home on, where it leads there by the whole path of one.
    at_home: Option<Vec<String>>,
}

impl Written {
    /// The path that `text` writes, or `None` where it is too long for one.
    pub(super) fn of(text: &str) -> Option<Self> {
        // The longest path of the three systems is 32 KiB long.
        if text.is_empty() || text.len() > 32 * 1024 {
            return None;
        }
        let text = text.strip_prefix("file://").unwrap_or(text);
        let (_, mut written) = split(text);
        // The shell has `~ada` for the home of another person.
        if written[0].starts_with('~') {
            written[0].truncate(1);
        }
        let mut names: Vec<String> = Vec::new();
        for name in written {
            match name.as_str() {
                "" | "." => {}
                ".." if names.last().is_some_and(|last| last != "..") => {
                    names.pop();
                }
                ".." => names.push(name),
                _ => names.push(as_windows_has_it(&name).to_owned()),
            }
        }
        let at_home = names
            .get(home(&names)..)
            .filter(|rest| rest.len() < names.len());
        let at_home = at_home.map(|rest| {
            let home = std::iter::once(HOMES[0].to_owned());
            home.chain(rest.iter().cloned()).collect()
        });
        Some(Self { names, at_home })
    }

    /// The last of its names, in small letters.
    pub(super) fn last(&self) -> &str {
        self.names.last().map_or("", String::as_str)
    }
}

/// The paths that `text` stands for: each of those that its braces with a comma name, `{.env,.env.local}`, and
/// beside one that ends with a `*` the same without it, since `.env*` names `.env` as well. Another sign for
/// any file is not read.
pub(super) fn written(text: &str) -> impl Iterator<Item = Written> {
    let each = if text.len() <= BRACES_MOST.0 {
        without_braces(text)
    } else {
        vec![text.to_owned()]
    };
    each.into_iter().flat_map(|text| {
        let short = text.trim_end_matches('*');
        let short = (short.len() < text.len()).then(|| Written::of(short));
        [Written::of(&text), short.flatten()].into_iter().flatten()
    })
}

/// A part of a text with braces.
enum Part<'t> {
    /// What stands there as it is.
    Text(&'t str),
    /// One of these stands there, and they are so many texts together, or [`BRACES_MOST`] where they are more.
    One(Vec<Vec<Part<'t>>>, usize),
}

/// What `text` is with each choice of its braces, and of those within them: the first ones, of which the last
/// braces change first.
pub(super) fn without_braces(text: &str) -> Vec<String> {
    let parts = parts(text);
    let nth = |nth| {
        let mut text = String::new();
        write(&parts, nth, &mut text);
        text
    };
    (0..texts(&parts)).map(nth).collect()
}

/// The parts of `text`, which is read once. A brace that nothing closes, and one within which no comma stands, is
/// a sign as any other.
fn parts(text: &str) -> Vec<Part<'_>> {
    let one = |choices: Vec<Vec<_>>| {
        let of = choices.iter().map(|choice| texts(choice)).sum::<usize>();
        Part::One(choices, of.min(BRACES_MOST.1))
    };
    let mut begins = 0;
    let mut read = Vec::new();
    // For each brace that is open: what stands before it, and the choices before the one that is read.
    let mut open: Vec<(Vec<Part<'_>>, Vec<Vec<Part<'_>>>)> = Vec::new();
    for (at, sign) in text.match_indices(['{', ',', '}']) {
        if sign != "{" && open.is_empty() {
            continue;
        }
        read.push(Part::Text(&text[begins..at]));
        begins = at + 1;
        if sign == "{" {
            open.push((std::mem::take(&mut read), Vec::new()));
        } else if sign == ","
            && let Some((_, choices)) = open.last_mut()
        {
            choices.push(std::mem::take(&mut read));
        } else if let Some((before, mut choices)) = open.pop() {
            choices.push(std::mem::replace(&mut read, before));
            if choices.len() == 1 {
                read.extend([Part::Text("{"), one(choices), Part::Text("}")]);
            } else {
                read.push(one(choices));
            }
        }
    }
    read.push(Part::Text(&text[begins..]));
    while let Some((before, choices)) = open.pop() {
        let last = std::mem::replace(&mut read, before);
        read.push(Part::Text("{"));
        for choice in choices {
            read.extend([one(vec![choice]), Part::Text(",")]);
        }
        read.push(one(vec![last]));
    }
    read
}

/// How many texts `parts` are, or [`BRACES_MOST`] where they are more.
fn texts(parts: &[Part<'_>]) -> usize {
    parts.iter().fold(1, |texts, part| match part {
        Part::Text(_) => texts,
        Part::One(_, of) => (texts * of).min(BRACES_MOST.1),
    })
}

/// Adds to `text` the `nth` text that `parts` are.
fn write(parts: &[Part<'_>], nth: usize, text: &mut String) {
    let mut left = nth;
    let mut chosen = Vec::new();
    for part in parts.iter().rev() {
        if let Part::One(_, of) = part {
            chosen.push(left % of);
            left /= of;
        }
    }
    for part in parts {
        match part {
            Part::Text(is) => text.push_str(is),
            Part::One(choices, _) => {
                let mut left = chosen.pop().unwrap_or_default();
                for choice in choices {
                    let of = texts(choice);
                    if left < of {
                        write(choice, left, text);
                        break;
                    }
                    left -= of;
                }
            }
        }
    }
}

/// `name` as Windows takes it: without the spaces and the points behind it, and without the stream that it names,
/// `.env::$DATA`.
fn as_windows_has_it(name: &str) -> &str {
    let name = name.split("::$").next().unwrap_or(name);
    match name.trim_end_matches([' ', '.']) {
        "" => name,
        rest => rest,
    }
}

/// How many of the first `names` of a path are the whole path of a home: `/home/<one>`, `/Users/<one>`,
/// `/root`, and `<drive>:\Users\<one>`, also as Git Bash and the Linux within Windows write the drive.
fn home(names: &[String]) -> usize {
    let names: Vec<&str> = names.iter().take(5).map(String::as_str).collect();
    let is_a_drive = |name: &str| name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic();
    match names[..] {
        ["/", "root", ..] => 2,
        ["/", "home", _, ..] | [_, "users", _, ..] if names[0].ends_with([':', '/']) => 3,
        ["/", drive, "users", _, ..] if is_a_drive(drive.trim_end_matches(':')) => 4,
        ["/", "mnt", drive, "users", _] if is_a_drive(drive) => 5,
        _ => 0,
    }
}

/// Whether `text` begins at a root and not in a folder that it does not say, and its names. The root, a
/// drive and the home are the first name of those that begin there.
fn split(text: &str) -> (bool, Vec<String>) {
    let text = text.replace('\\', "/").to_lowercase();
    let mut names: Vec<String> = text.split('/').map(str::to_owned).collect();
    let first = names[0].as_str();
    let drive = first.len() == 2 && first.ends_with(':');
    let whole = if HOMES.contains(&first) {
        names[0] = HOMES[0].to_owned();
        true
    } else {
        first.is_empty() && names.len() > 1 || drive
    };
    if whole && names[0].is_empty() {
        names[0] = "/".to_owned();
    }
    (whole, names)
}

/// Whether the names of a pattern name the names of a path.
fn matches(pattern: &[String], path: &[String]) -> bool {
    // Whether what was read of the pattern names the first names of the path, by how many.
    let mut reached = vec![false; path.len() + 1];
    reached[0] = true;
    for name in pattern {
        if name == "**" {
            let first = reached.iter().position(|&one| one).unwrap_or(reached.len());
            reached[first..].fill(true);
        } else {
            for at in (0..path.len()).rev() {
                reached[at + 1] = reached[at] && is(name, &path[at]);
            }
            reached[0] = false;
        }
    }
    reached[path.len()]
}

/// Whether the name of a pattern, in which `*` stands for any signs, names `name`.
fn is(pattern: &str, name: &str) -> bool {
    if !pattern.contains('*') {
        return pattern == name;
    }
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}
