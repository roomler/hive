//! The folder in which Hive keeps the records of the sessions that it launched, `<home>/sessions`: which path of
//! a call leads there.
//!
//! The daemon ends the processes that these records name, so a session writes none of them. Their names,
//! `session.json` and `tree.json`, stand in many a project. So a path is held against the whole path of the
//! folder, name by name, and never by the name of a file. The daemon says once where its home and the person's
//! folder stand ([`Records::of`]), and a call reads no disk.
//!
//! A path is spelled as `hive_core::place` spells it, in its letter case, its slashes and its drives. On top of that
//! a `..` takes away the name before it, `~`, `$HOME` and `$HIVE_HOME` stand for what the daemon knows, `*` and
//! `?` match within a name, and on Windows `ABCDEF~1` is a longer name that begins so. A relative path is read
//! from the folder into which the same text went before, with `cd` or `Set-Location`. Where the text does not say
//! it, as after a parenthesis, the path passes.

use std::borrow::Cow;
use std::rc::Rc;

use hive_core::place::{Folder, Spelling, System};

use super::{Files, TARGET, goes_on, target, writes};

/// The folder of the records in the home.
pub const FOLDER: &str = "sessions";

/// The programs that remove what they name.
const REMOVES: [&str; 7] = ["del", "erase", "rd", "remove-item", "ri", "rm", "rmdir"];

/// The programs that move or rename what they name.
const MOVES: [&str; 7] = ["mi", "move", "move-item", "mv", "ren", "rename-item", "rni"];

/// The commands that go into the folder that they name.
const GOES: [&str; 6] = [
    "cd",
    "chdir",
    "pushd",
    "push-location",
    "set-location",
    "sl",
];

/// The commands that go back into one that the text does not name there.
const GOES_BACK: [&str; 2] = ["popd", "pop-location"];

/// The most names of the folder that a text went into. In a deeper one a relative path is not read, so that the
/// time does not grow with the square of the text.
const DEEP_MOST: usize = 32;

/// What code calls to write, move or remove a file, in small letters.
const SIGNS: [&str; 15] = [
    ".delete(",
    ".remove(",
    ".rm(",
    "os.replace(",
    "put_contents",
    "rename",
    "rm_r",
    "rmdir",
    "rmsync",
    "rmtree",
    "shutil.move(",
    "touch",
    "truncate",
    "unlink",
    "write",
];

/// What code calls to copy a file, in small letters: the first that it is given is read, and what stands behind it is
/// written.
const COPIES: [&str; 4] = [".cp(", "copyfile", "cpsync(", "shutil.copy"];

/// The most copies in one code that are looked at, so that the time does not grow with the square of the code.
const COPIES_MOST: usize = 16;

/// The options of PowerShell, in small letters, whose value is no path.
const NO_PATHS: [&str; 10] = [
    "-delimiter",
    "-ea",
    "-encoding",
    "-erroraction",
    "-errorvariable",
    "-exclude",
    "-filter",
    "-include",
    "-itemtype",
    "-width",
];

/// How code and a text of PowerShell name the folder of the person.
const USERS: [&str; 7] = [
    "~",
    "$HOME",
    "${HOME}",
    "$env:HOME",
    "$env:USERPROFILE",
    "${env:USERPROFILE}",
    "%USERPROFILE%",
];

/// How they name the home of Hive.
const HOMES: [&str; 5] = [
    "$HIVE_HOME",
    "${HIVE_HOME}",
    "$env:HIVE_HOME",
    "${env:HIVE_HOME}",
    "%HIVE_HOME%",
];

/// Where a path stands beside the folder of the records.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stands {
    /// It is a folder above it.
    Above,
    /// It is the folder itself.
    Itself,
    /// It is in it.
    Below,
    Elsewhere,
}

impl Stands {
    /// Whether what is written to the path is written into the folder.
    pub(super) fn is_within(self) -> bool {
        matches!(self, Self::Itself | Self::Below)
    }
}

/// The names of the path of the folder into which a text went, or `None` where that is not known.
pub(super) type Way = Option<Rc<[String]>>;

/// What the text of a call says about the paths behind it.
#[derive(Clone, Default, Debug)]
pub(super) struct Near {
    /// The folder into which it went.
    pub(super) folder: Way,
    /// Whether it gives `HOME` a value of its own.
    own_user: bool,
    /// Whether it gives `HIVE_HOME` one.
    own_home: bool,
}

impl Near {
    /// What `input`, the input of a call as the harness gave it, says before any of its commands.
    pub(super) fn of(input: &str) -> Self {
        Self {
            folder: None,
            own_user: assigns(input, "HOME") || assigns(input, "USERPROFILE"),
            own_home: assigns(input, "HIVE_HOME"),
        }
    }
}

/// Whether a text of JSON gives the variable `name` a value.
fn assigns(input: &str, name: &str) -> bool {
    input.match_indices(name).any(|(at, _)| {
        let before = &input[..at];
        // A line begins behind the two signs `\n` there.
        let begins = ["\\n", "\\r", "\\t"]
            .iter()
            .any(|end| before.ends_with(end));
        (begins || !before.ends_with(goes_on))
            && input[at + name.len()..]
                .trim_start_matches(' ')
                .starts_with('=')
    })
}

/// The folder of the records of one home.
#[derive(Clone, Debug)]
pub struct Records {
    system: System,
    /// The home, as the daemon names it.
    home: String,
    /// The folder of the person.
    user: Option<String>,
    /// The names of the path of the folder, for each way in which the home is spelled.
    folders: Vec<Vec<String>>,
    /// The same as code may name it, with `/` between the names.
    spelled: Vec<String>,
    /// Its paths below the folder of the person, spelled in the same way.
    below_user: Vec<String>,
}

impl Records {
    /// The records of the home that each of `homes` names, on `system`, where the folder of the person is `user`.
    /// A path that is not absolute names none. There are none where no home is left.
    pub fn of(system: System, homes: &[&str], user: Option<&str>) -> Option<Self> {
        let mut records = Self {
            system,
            home: (*homes.first()?).to_owned(),
            user: user.map(str::to_owned),
            folders: Vec::new(),
            spelled: Vec::new(),
            below_user: Vec::new(),
        };
        let near = Near::default();
        let user = user.and_then(|user| records.names(user, &near));
        for home in homes {
            let Some(mut names) = records.names(home, &near) else {
                continue;
            };
            names.push(FOLDER.to_owned());
            if records.folders.contains(&names) {
                continue;
            }
            let whole = names.join("/");
            match names[0].strip_suffix(':') {
                Some(drive) => {
                    let below = names[1..].join("/");
                    records.spelled.push(format!("/{drive}/{below}"));
                    records.spelled.push(whole);
                }
                None => records.spelled.push(format!("/{whole}")),
            }
            if let Some(below) = user.as_ref().and_then(|user| names.strip_prefix(&user[..])) {
                records.below_user.push(below.join("/"));
            }
            records.folders.push(names);
        }
        (!records.folders.is_empty()).then_some(records)
    }

    /// Where `word` of a call leads.
    pub(super) fn stands(&self, word: &str, near: &Near) -> Stands {
        self.led(word, near, |names| {
            let of = |folder: &Vec<String>| {
                let mut both = names.iter().zip(folder);
                if !both.all(|(name, known)| self.is_named(name, known)) {
                    return Stands::Elsewhere;
                }
                match names.len().cmp(&folder.len()) {
                    std::cmp::Ordering::Less => Stands::Above,
                    std::cmp::Ordering::Equal => Stands::Itself,
                    std::cmp::Ordering::Greater => Stands::Below,
                }
            };
            let mut all = self.folders.iter().map(of);
            all.find(|stands| *stands != Stands::Elsewhere)
        })
        .flatten()
        .unwrap_or(Stands::Elsewhere)
    }

    /// The names of the path to which `word` leads.
    fn names(&self, word: &str, near: &Near) -> Option<Vec<String>> {
        self.led(word, near, |names| {
            names.iter().map(|name| (*name).to_owned()).collect()
        })
    }

    /// What `said` says of the names of the path to which `word` leads, or `None` where that is not known.
    fn led<T>(&self, word: &str, near: &Near, said: impl FnOnce(&[&str]) -> T) -> Option<T> {
        let is_windows = self.system == System::Windows;
        let is_slash = |c: char| c == '/' || is_windows && c == '\\';
        let path = self.expanded(word, near)?;
        let is_rooted = path.starts_with(is_slash) || is_windows && path[1..].starts_with(':');
        let spelled;
        let (from, path): (&[String], &str) = if is_rooted {
            let folder = Folder::new(path.into_owned()).ok()?;
            spelled = Spelling::of(self.system, &folder);
            let key = spelled.key();
            // `\shop` and `C:shop` go on from a folder that no call names.
            if is_windows && !(key[1..].starts_with(":\\") || key.starts_with("\\\\")) {
                return None;
            }
            (&[], key)
        } else {
            (near.folder.as_deref()?, &path)
        };
        let mut names: Vec<&str> = from.iter().map(String::as_str).collect();
        for name in path.split(is_slash) {
            match name {
                "" | "." => {}
                ".." => {
                    names.pop();
                }
                // Windows takes no dot and no blank at the end of a name.
                name if is_windows => names.push(match name.trim_end_matches(['.', ' ']) {
                    "" => name,
                    cut => cut,
                }),
                name => names.push(name),
            }
        }
        Some(said(&names))
    }

    /// `word` with what the daemon knows in the place of `~` and of a variable with which it begins, or `None`
    /// where it is empty or begins with what the daemon does not know.
    fn expanded<'w>(&self, word: &'w str, near: &Near) -> Option<Cow<'w, str>> {
        let word = match word.strip_prefix("file://") {
            Some(path) if self.system == System::Windows => path.trim_start_matches('/'),
            Some(path) => path,
            None => word,
        };
        let user = || self.user.as_deref().filter(|_| !near.own_user);
        let (known, rest) = if let Some(rest) = word.strip_prefix('~') {
            (user()?, rest)
        } else if word.starts_with(['$', '%']) {
            let (name, rest) = variable(word)?;
            let known = match name.to_ascii_lowercase().as_str() {
                "home" | "userprofile" => user()?,
                "hive_home" if !near.own_home => &self.home,
                _ => return None,
            };
            (known, rest)
        } else {
            // The first sign may take more than one byte, and then names no drive.
            let is_open =
                word.is_empty() || !word.is_char_boundary(1) && self.system == System::Windows;
            return (!is_open).then_some(Cow::Borrowed(word));
        };
        (rest.is_empty() || rest.starts_with(['/', '\\']))
            .then(|| Cow::Owned(format!("{known}{rest}")))
    }

    /// Whether `name` of a path of a call is `known`, a name of the folder's.
    fn is_named(&self, name: &str, known: &str) -> bool {
        let is_one = if self.system == System::Linux {
            name == known
        } else {
            name.chars().flat_map(char::to_lowercase).eq(known.chars())
        };
        is_one
            || name.contains(['*', '?']) && matches(name, known, self.system != System::Linux)
            || self.system == System::Windows && is_short_for(name, known)
    }

    /// Whether `text`, which is code or stands before it, names the folder or a path in it: by its whole path, or
    /// behind `~` or a variable that the text of the call leaves as it is.
    pub(super) fn is_in(&self, text: &str, near: &Near) -> bool {
        let mut plain = String::with_capacity(text.len());
        for c in text.chars() {
            let c = if c == '\\' { '/' } else { c };
            if c == '/' && plain.ends_with('/') {
                continue;
            }
            if self.system == System::Linux {
                plain.push(c);
            } else {
                plain.extend(c.to_lowercase());
            }
        }
        let is_known = |folder: &str| {
            plain.match_indices(folder).any(|(at, _)| {
                let behind = &plain[at + folder.len()..];
                let behind = behind.strip_prefix('.').unwrap_or(behind);
                !plain[..at].ends_with(|c| goes_on(c) || c == '.') && !behind.starts_with(goes_on)
            })
        };
        let is_behind = |names: &[&str], below: &str| {
            names.iter().any(|name| {
                let folder = format!("{name}/{below}");
                is_known(&if self.system == System::Linux {
                    folder
                } else {
                    folder.to_lowercase()
                })
            })
        };
        let mut below_user = self.below_user.iter();
        self.spelled.iter().any(|folder| is_known(folder))
            || !near.own_user && below_user.any(|below| is_behind(&USERS, below))
            || !near.own_home && is_behind(&HOMES, FOLDER)
    }

    /// Whether `code` copies a file into the folder.
    fn is_copied_into(&self, code: &str, near: &Near) -> bool {
        let small = code.to_ascii_lowercase();
        COPIES.iter().any(|copy| {
            let mut calls = small.match_indices(copy).take(COPIES_MOST);
            calls.any(|(at, _)| {
                let given = code[at..].split([';', '\n']).next();
                let to = given.and_then(|given| given.split_once(','));
                to.is_some_and(|(_, to)| self.is_in(to, near))
            })
        })
    }

    /// Whether `program`, given these words and with the text `behind` them, writes, moves or removes one of the
    /// records.
    pub(super) fn are_written(
        &self,
        program: &str,
        words: &[&str],
        behind: &str,
        near: &Near,
    ) -> bool {
        let stands =
            |word: &str| value(word).map_or(Stands::Elsewhere, |word| self.stands(word, near));
        let words = &paths(program, words)[..];
        if REMOVES.contains(&program) {
            // The options of Windows stand in one word as well, `/s/q`, and Git Bash writes them `//s`.
            let of_windows = !matches!(program, "rm" | "ri" | "remove-item");
            let is_deep = words.iter().any(|word| {
                word.starts_with('-') && word.contains(['r', 'R'])
                    || of_windows && word.starts_with('/') && word.contains(['s', 'S'])
            });
            return words.iter().any(|word| match stands(word) {
                Stands::Below => true,
                Stands::Above | Stands::Itself => is_deep,
                Stands::Elsewhere => false,
            });
        }
        if MOVES.contains(&program) {
            let target = target(words);
            return words.iter().any(|word| {
                let stands = stands(word);
                stands.is_within() || stands == Stands::Above && target != Some(*word)
            });
        }
        // `Copy-Item <file>` copies it into the folder in which it runs.
        let is_alone = words.iter().filter(|word| value(word).is_some()).count() < 2;
        if TARGET.contains(&program) && is_alone {
            return false;
        }
        writes(
            program,
            words,
            behind,
            &Kept {
                records: self,
                near,
            },
        )
    }
}

/// The folder of the records, as what a program writes is held against it.
pub(super) struct Kept<'a> {
    pub(super) records: &'a Records,
    pub(super) near: &'a Near,
}

impl Files for Kept<'_> {
    fn word(&self, word: &str) -> bool {
        value(word).is_some_and(|word| self.records.stands(word, self.near).is_within())
    }

    /// Code that reads the records is left alone, so it takes a sign that it writes.
    fn code(&self, text: &str) -> bool {
        self.records.is_in(text, self.near)
            && (may_write(text) || self.records.is_copied_into(text, self.near))
    }

    fn given(&self, text: &str) -> bool {
        self.records.is_in(text, self.near)
    }
}

/// The folder into which a text goes with `program`, given these words: `None` where it goes nowhere, and an
/// empty one where that is not known.
pub(super) fn goes(records: &Records, program: &str, words: &[&str], near: &Near) -> Option<Way> {
    if GOES_BACK.contains(&program) {
        return Some(None);
    }
    if !GOES.contains(&program) {
        return None;
    }
    let is_back = words.contains(&"-");
    let named = words.iter().find_map(|word| value(word)).unwrap_or("~");
    let folder = records.names(named, near);
    let folder = folder.filter(|names| !is_back && names.len() <= DEEP_MOST);
    Some(folder.map(Rc::from))
}

/// The words of `program` without the options whose value is no path, and without their values.
fn paths<'w>(program: &str, words: &[&'w str]) -> Vec<&'w str> {
    let mut words = words.iter().copied();
    let mut paths = Vec::with_capacity(words.len());
    while let Some(word) = words.next() {
        let takes_another = word.starts_with('-')
            && (matches!((program, word), ("touch", "-d" | "-t") | ("truncate", "-s"))
                || NO_PATHS
                    .iter()
                    .any(|option| word.eq_ignore_ascii_case(option)));
        if takes_another {
            words.next();
        } else {
            paths.push(word);
        }
    }
    paths
}

/// The path that a word may be: itself, or what stands behind the sign of an option for a path, `-Path:C:\shop`. The
/// options of Windows begin with a slash: `/s`.
fn value(word: &str) -> Option<&str> {
    if word.starts_with('-') {
        let (option, value) = word.split_once([':', '='])?;
        let option = option.to_ascii_lowercase();
        let is_for_a_path = ["path", "dest", "target"]
            .iter()
            .any(|of| option.contains(of));
        return is_for_a_path.then_some(value);
    }
    (!(word.starts_with('/') && word.len() == 2)).then_some(word)
}

/// The name of the variable with which `word` begins, and what stands behind it: of `$HOME/a`, `${HOME}/a`,
/// `${HOME:-/srv}/a`, `$env:HOME\a` and `%HOME%\a`.
fn variable(word: &str) -> Option<(&str, &str)> {
    let (name, rest) = if let Some(word) = word.strip_prefix("${") {
        word.split_once('}')?
    } else if let Some(word) = word.strip_prefix('%') {
        word.split_once('%')?
    } else {
        let word = word.strip_prefix('$')?;
        let ends = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | ':'));
        word.split_at(word.find(ends).unwrap_or(word.len()))
    };
    let is_of_powershell = name
        .get(..4)
        .is_some_and(|env| env.eq_ignore_ascii_case("env:"));
    let name = if is_of_powershell { &name[4..] } else { name };
    Some((name.split_once(":-").map_or(name, |(name, _)| name), rest))
}

/// Whether `pattern` with its `*` and `?` matches `name`. As in a shell, neither stands for a dot at the beginning.
fn matches(pattern: &str, name: &str, any_case: bool) -> bool {
    if name.starts_with('.') && !pattern.starts_with('.') {
        return false;
    }
    let (pattern, name) = (pattern.as_bytes(), name.as_bytes());
    let is_one =
        |of: u8, with: u8| of == b'?' || of == with || any_case && of.eq_ignore_ascii_case(&with);
    let (mut at, mut on) = (0, 0);
    // The last `*`, and how much of the name it holds so far.
    let mut star = None;
    while on < name.len() {
        if pattern.get(at) == Some(&b'*') {
            star = Some((at, on));
            at += 1;
        } else if pattern.get(at).is_some_and(|of| is_one(*of, name[on])) {
            at += 1;
            on += 1;
        } else if let Some((begins, held)) = star {
            star = Some((begins, held + 1));
            (at, on) = (begins + 1, held + 1);
        } else {
            return false;
        }
    }
    pattern[at..].iter().all(|sign| *sign == b'*')
}

/// Whether `name` is of the form that Windows gives a long name, `ABCDEF~1`, and `known` begins with its letters.
fn is_short_for(name: &str, known: &str) -> bool {
    let Some((letters, number)) = name.split_once('~') else {
        return false;
    };
    let known = known.chars().filter(|c| !matches!(c, '.' | ' '));
    !letters.is_empty()
        && letters.chars().count() <= 6
        && number.starts_with(|c: char| c.is_ascii_digit())
        && letters
            .chars()
            .flat_map(char::to_lowercase)
            .zip(known.chain(std::iter::repeat('\0')))
            .all(|(letter, of)| letter == of)
}

/// Whether code holds a sign that it writes, moves or removes a file: a call by its name ([`SIGNS`]), or the mode
/// with which it opens one, `open(file, 'w')`, `open(file, mode="a")`, `path.open('w')` and `open(F, ">file")`, or
/// the program `rm` that it runs, `'rm -rf a'` and `['rm', 'a']`.
fn may_write(code: &str) -> bool {
    let code = code.to_ascii_lowercase();
    let is_called = SIGNS.iter().any(|sign| {
        code.match_indices(sign).any(|(at, _)| {
            // What is printed is written into no file.
            !["stdout.", "stderr."]
                .iter()
                .any(|to| code[..at].ends_with(to))
        })
    });
    let is_a_mode = |(at, quote): (usize, &str)| {
        let behind = &code[at + 1..];
        let ends = behind
            .bytes()
            .take(4)
            .position(|c| c == quote.as_bytes()[0]);
        let mode = &behind.as_bytes()[..ends.unwrap_or(0)];
        let writes = mode.iter().any(|c| matches!(c, b'a' | b'w' | b'x' | b'+'));
        let is_one =
            writes && mode.iter().all(|c| b"abrtwx+".contains(c)) || behind.starts_with('>');
        let before = code[..at].trim_end();
        is_one && (before.ends_with([',', '=']) || before.ends_with(".open("))
    };
    let runs_rm = |(at, _): (usize, &str)| {
        let (before, behind) = (&code[..at], &code[at + 2..]);
        let is_begun = before.ends_with(['\'', '"']);
        is_begun && behind.starts_with(['\'', '"', ' '])
            || !before.ends_with(goes_on) && behind.starts_with(" -")
    };
    is_called
        || code.match_indices(['\'', '"']).any(is_a_mode)
        || code.match_indices("rm").any(runs_rm)
}

#[cfg(test)]
mod tests;
