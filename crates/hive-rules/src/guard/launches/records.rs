//! The home of Hive: which path of a call leads to what stands there.
//!
//! The daemon ends the processes that the records in `<home>/sessions` name, and it reads its settings, its keys and
//! its store in the home. So a session that it launched writes nothing straight in the home, nor in a folder there
//! that Hive knows ([`FOLDERS`]). Within another folder of the home it goes on, since a workspace or a profile of the
//! person may stand there. Where the folder of the person is the home, or stands in it, the records alone are kept.
//!
//! The names there, such as `tree.json` and `logs`, stand in many a project. So a path is held against the whole path
//! of the home, name by name, and never by the name of a file. The daemon says once where its home and the person's
//! folder stand ([`Records::of`]), and a call reads no disk.
//!
//! A path is spelled as `hive_core::place` spells it, in its letter case, its slashes and its drives. On top of that
//! a `..` takes away the name before it, `~`, `$HOME` and `$HIVE_HOME` stand for what the daemon knows, `*` and
//! `?` match within a name, and on Windows `ABCDEF~1` is a longer name that begins so. A relative path is read
//! from the folder into which the same text went before, with `cd` or `Set-Location`. Where the text does not say
//! it, as after a parenthesis, the path passes.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use hive_core::place::{Folder, Spelling, System};

use super::{Files, TARGET, goes_on, target, writes};

/// The folder of the records in the home.
pub const FOLDER: &str = "sessions";

/// The folders of the home that Hive knows: those that it makes there, and those of the definitions.
pub const FOLDERS: [&str; 20] = [
    "bin",
    "blobs",
    "export",
    "import",
    "jobs-started",
    "landscapes",
    "launching",
    "logs",
    "projects",
    "roles",
    "rules",
    FOLDER,
    "setup",
    "spool",
    "statusline",
    "swarms",
    "taken",
    "templates",
    "vault",
    "workflows",
];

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
const SIGNS: [&str; 16] = [
    ".delete(",
    ".remove(",
    ".rm(",
    "appendfile",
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

/// What code calls to move a file, in small letters, where the place to which it goes stands behind a comma.
const MOVED: [&str; 3] = ["move(", "os.replace(", "rename"];

/// The most places of one code at which the home or `rm` is named that are looked at, for the same reason.
const NAMED_MOST: usize = 16;

/// What code calls to write a text into a file that is open or that it named before, in small letters: what it is given
/// is a text and no path.
const TEXTS: [&str; 6] = [
    ".write(",
    ".write_bytes(",
    ".write_text(",
    ".writelines(",
    ".writerow(",
    ".writerows(",
];

/// What code calls, in small letters, with a string that holds a command and that it does not run.
const NO_RUNS: [&str; 5] = ["append", "replace", "replaceall", "write", "write_text"];

/// The most signs before the mode of a file in which the call that is given it is looked for.
const CALLED_MOST: usize = 256;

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

/// Where a path stands beside the folder that is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Stands {
    /// It is a folder above it.
    Above,
    /// It is the folder itself.
    Itself,
    /// It is in it, and not within a folder that Hive does not know.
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

/// What is kept of one home: the home, or the folder of the records alone.
#[derive(Clone, Debug)]
pub struct Records {
    system: System,
    /// The home, as the daemon names it.
    home: String,
    /// The folder of the person.
    user: Option<String>,
    /// Whether the home is kept, and not the folder of the records alone.
    is_whole: bool,
    /// The names of the path of the folder that is kept, for each way in which the home is spelled.
    folders: Vec<Vec<String>>,
    /// The same as code may name it, with `/` between the names.
    spelled: Vec<String>,
    /// Its paths below the folder of the person, spelled in the same way.
    below_user: Vec<String>,
}

impl Records {
    /// What is kept of the home that each of `homes` names, on `system`, where the folder of the person is `user`.
    /// A path that is not absolute names none. There are none where no home is left.
    pub fn of(system: System, homes: &[&str], user: Option<&str>) -> Option<Self> {
        let mut records = Self {
            system,
            home: (*homes.first()?).to_owned(),
            user: user.map(str::to_owned),
            is_whole: true,
            folders: Vec::new(),
            spelled: Vec::new(),
            below_user: Vec::new(),
        };
        let near = Near::default();
        let user = user.and_then(|user| records.names(user, &near));
        let homes = homes.iter().filter_map(|home| records.names(home, &near));
        let homes: Vec<Vec<String>> = homes.collect();
        let holds_user = |home: &Vec<String>| {
            let user = user.as_ref();
            user.is_some_and(|user| user.starts_with(home))
        };
        records.is_whole = !homes.iter().any(holds_user);
        for mut names in homes {
            if !records.is_whole {
                names.push(FOLDER.to_owned());
            }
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
                None => {
                    // `Spelling` puts three folders of macOS under `/private`, and code may name them without it.
                    let plain = whole.strip_prefix("private/");
                    let is_of_macos = system == System::MacOs;
                    let plain = plain
                        .filter(|_| is_of_macos)
                        .map(|whole| format!("/{whole}"));
                    records.spelled.extend(plain);
                    records.spelled.push(format!("/{whole}"));
                }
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
                    std::cmp::Ordering::Greater => {
                        let is_straight = names.len() == folder.len() + 1;
                        let mut known = FOLDERS.iter();
                        let is_kept = !self.is_whole
                            || is_straight
                            || known.any(|known| self.is_named(names[folder.len()], known));
                        if is_kept {
                            Stands::Below
                        } else {
                            Stands::Elsewhere
                        }
                    }
                }
            };
            let mut all = self.folders.iter().map(of);
            all.find(|stands| *stands != Stands::Elsewhere)
        })
        .flatten()
        .unwrap_or(Stands::Elsewhere)
    }

    /// Whether `word`, to which something is copied or moved, is a folder straight in the home that Hive does not know: a
    /// workspace of the person. It is named as a folder, `work/` or `.`, or by a name without a dot, as no file of the
    /// home has.
    pub(super) fn is_workspace(&self, word: &str, near: &Near) -> bool {
        let is_folder = word.ends_with(['/', '\\']) || word.ends_with("/.") || word == ".";
        let is_one = self.led(word, near, |names| {
            let Some((name, home)) = names.split_last() else {
                return false;
            };
            let is_home = |folder: &Vec<String>| {
                let mut both = home.iter().zip(folder);
                home.len() == folder.len() && both.all(|(name, known)| self.is_named(name, known))
            };
            self.is_whole
                && (is_folder || !name.contains('.'))
                && !FOLDERS.iter().any(|known| self.is_named(name, known))
                && self.folders.iter().any(is_home)
        });
        is_one.unwrap_or_default()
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

    /// `text`, which is code or stands before it, with `/` between the names of its paths, and in small letters where
    /// the system takes each case.
    fn plain(&self, text: &str) -> String {
        self.signs(text).map(|(_, sign)| sign).collect()
    }

    /// The signs of that, each with the place in `text` of the sign that it was made of.
    fn signs<'t>(&self, text: &'t str) -> impl Iterator<Item = (usize, char)> + use<'t> {
        let any_case = self.system != System::Linux;
        let mut is_behind_a_slash = false;
        let signs = text.char_indices().filter_map(move |(at, c)| {
            let c = if c == '\\' { '/' } else { c };
            let is_one_more = c == '/' && is_behind_a_slash;
            is_behind_a_slash = c == '/';
            (!is_one_more).then_some((at, c))
        });
        signs.flat_map(move |(at, c)| {
            let small = any_case.then(|| c.to_lowercase());
            let same = (!any_case).then_some(c);
            small
                .into_iter()
                .flatten()
                .chain(same)
                .map(move |c| (at, c))
        })
    }

    /// The path that `named` found in `text`, as it stands there, to its end.
    fn written<'t>(&self, text: &'t str, named: &Named) -> &'t str {
        let place = |of: usize| {
            let mut at = 0;
            let mut signs = self.signs(text);
            let found = signs.find(|(_, sign)| {
                let is_there = at >= of;
                at += sign.len_utf8();
                is_there
            });
            found.map_or(text.len(), |(at, _)| at)
        };
        let (begins, behind) = (place(named.at), place(named.end));
        let ends = |c: char| c.is_whitespace() || "'\"`,;()<>|".contains(c);
        let rest = text[behind..].find(ends);
        &text[begins..rest.map_or(text.len(), |at| behind + at)]
    }

    /// Each place at which `plain` names the folder that is kept or a path in it: by its whole path, or behind `~` or
    /// a variable that the text of the call leaves as it is.
    fn named(&self, plain: &str, near: &Near) -> Vec<Named> {
        let mut found = Vec::new();
        let mut look = |folder: &str| {
            for (at, _) in plain.match_indices(folder) {
                let end = at + folder.len();
                let behind = &plain[end..];
                let goes = behind.strip_prefix('.').unwrap_or(behind);
                if plain[..at].ends_with(|c| goes_on(c) || c == '.') || goes.starts_with(goes_on) {
                    continue;
                }
                if let Some(of_records) = self.is_kept(behind) {
                    found.push(Named {
                        at,
                        end,
                        of_records,
                    });
                }
            }
        };
        let mut behind = |names: &[&str], below: &str| {
            for name in names {
                let folder = format!("{name}{below}");
                look(&if self.system == System::Linux {
                    folder
                } else {
                    folder.to_lowercase()
                });
            }
        };
        if !near.own_user {
            for below in &self.below_user {
                behind(&USERS, &format!("/{below}"));
            }
        }
        if !near.own_home {
            let records = format!("/{FOLDER}");
            behind(&HOMES, if self.is_whole { "" } else { &records });
        }
        for folder in &self.spelled {
            look(folder);
        }
        found.sort_by_key(|named| named.at);
        found
    }

    /// Whether a path that goes on with `behind` from the folder that is kept leads to the records, or `None` where it
    /// leads into a folder that Hive does not know.
    fn is_kept(&self, behind: &str) -> Option<bool> {
        if !self.is_whole {
            return Some(true);
        }
        let of_a_name = |c: char| goes_on(c) || matches!(c, '.' | '*' | '?');
        let Some(path) = behind.strip_prefix('/') else {
            return Some(false);
        };
        let (name, rest) = path.split_at(path.find(|c| !of_a_name(c)).unwrap_or(path.len()));
        let is_deep = rest
            .strip_prefix('/')
            .is_some_and(|rest| rest.starts_with(|c| of_a_name(c) || matches!(c, '$' | '{' | '%')));
        (!is_deep || name.contains(['*', '?']) || FOLDERS.contains(&name)).then_some(name == FOLDER)
    }

    /// Whether `text`, which is code or stands before it, names the folder that is kept or a path in it.
    pub(super) fn is_in(&self, text: &str, near: &Near) -> bool {
        !self.named(&self.plain(text), near).is_empty()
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
}

/// What is kept of the home, as what a program writes is held against it.
pub(super) struct Kept<'a> {
    pub(super) records: &'a Records,
    pub(super) near: &'a Near,
    /// The path that was found to be written, as the call wrote it.
    pub(super) found: &'a RefCell<Option<String>>,
}

impl Kept<'_> {
    /// Keeps `path` for the reason where `is_written`, which it gives back.
    fn says(&self, is_written: bool, path: &str) -> bool {
        if is_written {
            *self.found.borrow_mut() = Some(path.to_owned());
        }
        is_written
    }

    /// Whether `program`, given these words and with the text `behind` them, writes, moves or removes what
    /// is kept.
    pub(super) fn are_written(&self, program: &str, words: &[&str], behind: &str) -> bool {
        let stands = |word: &str| {
            value(word).map_or(Stands::Elsewhere, |word| {
                self.records.stands(word, self.near)
            })
        };
        let words = &paths(program, words)[..];
        if REMOVES.contains(&program) {
            // The options of Windows stand in one word as well, `/s/q`, and Git Bash writes them `//s`.
            let of_windows = !matches!(program, "rm" | "ri" | "remove-item");
            let is_deep = words.iter().any(|word| {
                word.starts_with('-') && word.contains(['r', 'R'])
                    || of_windows && word.starts_with('/') && word.contains(['s', 'S'])
            });
            return words.iter().any(|word| {
                let is_removed = match stands(word) {
                    Stands::Below => true,
                    Stands::Above | Stands::Itself => is_deep,
                    Stands::Elsewhere => false,
                };
                self.says(is_removed, word)
            });
        }
        if MOVES.contains(&program) {
            let target = target(words);
            return words.iter().any(|word| {
                let is_target = target == Some(*word);
                let is_moved = match stands(word) {
                    Stands::Below | Stands::Itself => {
                        !(is_target && self.records.is_workspace(word, self.near))
                    }
                    Stands::Above => !is_target,
                    Stands::Elsewhere => false,
                };
                self.says(is_moved, word)
            });
        }
        // `Copy-Item <file>` copies it into the folder in which it runs.
        let is_alone = words.iter().filter(|word| value(word).is_some()).count() < 2;
        if TARGET.contains(&program) && is_alone {
            return false;
        }
        writes(program, words, behind, self)
    }
}

impl Files for Kept<'_> {
    fn word(&self, word: &str) -> bool {
        value(word).is_some_and(|word| {
            let is_written = self.records.stands(word, self.near).is_within();
            self.says(is_written, word)
        })
    }

    fn target(&self, word: &str) -> bool {
        !self.records.is_workspace(word, self.near) && self.word(word)
    }

    /// Code that reads is left alone, so it takes a sign that it writes: anywhere in the code where it names the
    /// records, and for the rest of the home at the place that names it, since a script that writes a page of a
    /// project may well name a file of the home.
    fn code(&self, text: &str) -> bool {
        let plain = self.records.plain(text);
        let named = self.records.named(&plain, self.near);
        let of_records = named.iter().find(|named| named.of_records);
        let written = of_records.filter(|_| may_write(text)).or_else(|| {
            let mut named = named.iter().take(NAMED_MOST);
            named.find(|named| named.is_written(&plain))
        });
        // Where the code copies a file into the home, the place to which it goes stands last.
        let written = written.or_else(|| {
            let last = named.last()?;
            let is_copied = self.records.is_copied_into(text, self.near);
            is_copied.then_some(last)
        });
        written.is_some_and(|named| self.says(true, self.records.written(text, named)))
    }

    fn given(&self, text: &str) -> bool {
        let named = self.records.named(&self.records.plain(text), self.near);
        named
            .first()
            .is_some_and(|named| self.says(true, self.records.written(text, named)))
    }
}

/// A place of a code at which it names the folder that is kept, or a path in it.
struct Named {
    /// Where the name of the folder begins, and where it ends.
    at: usize,
    end: usize,
    /// Whether it is a path of the records.
    of_records: bool,
}

impl Named {
    /// Whether the statement of `code` that names the path writes, moves or removes it: what stands around the path,
    /// from the comma before it to the second one behind it, holds a sign of that, `open(path, 'w')`, or the statement
    /// moves something there or runs `rm`. What an open file is given, `file.write('~/.hive')`, is a text and no path, and
    /// so is a path that does not begin a string of the code, as one in a line of a page that a script writes.
    fn is_written(&self, code: &str) -> bool {
        let begins = begins(code, self.at);
        let behind = &code[self.end..];
        let behind = &behind[..behind.find(ENDS).unwrap_or(behind.len())];
        let to = behind.match_indices(',').nth(1);
        let to = to.map_or(behind.len(), |(at, _)| at);
        let code = code[begins..self.end + to].to_ascii_lowercase();
        let before = &code[..self.at - begins];
        if runs_rm(before) {
            return true;
        }
        if !begins_a_string(before) {
            return false;
        }
        let calls = without_strings(&code);
        let called = &calls[..before.len()];
        let texts = TEXTS.iter();
        let texts = texts.filter_map(|text| Some(called.rfind(text)? + text.len()));
        let from = called.rfind(',').max(texts.max()).unwrap_or(0);
        MOVED.iter().any(|sign| called.contains(sign))
            || is_called(&calls[from..])
            || opens_to_write(&code, from)
    }
}

/// What ends a statement of code.
const ENDS: [char; 2] = [';', '\n'];

/// The signs between which a string of code stands.
const QUOTES: [char; 3] = ['\'', '"', '`'];

/// Where the statement of `code` begins in which the place `at` stands.
fn begins(code: &str, at: usize) -> usize {
    code[..at].rfind(ENDS).map_or(0, |at| at + 1)
}

/// Where the string begins that is open at the end of `before`, the beginning of a statement, or `None` where none is.
fn open_string(before: &str) -> Option<usize> {
    let quotes = before.match_indices(QUOTES);
    quotes.fold(None, |open: Option<usize>, (at, quote)| match open {
        None => Some(at),
        Some(from) if before[from..].starts_with(quote) => None,
        open => open,
    })
}

/// Whether what stands behind `before`, the beginning of a statement in small letters, begins a string of the code,
/// itself or behind the `>` with which Perl writes a file: one that is given to a call or is a part of a table or of
/// another value. A quote or an accent in the prose of a page has a word before it.
fn begins_a_string(before: &str) -> bool {
    let Some(at) = open_string(before) else {
        return false;
    };
    if !before[at + 1..]
        .trim_matches(' ')
        .trim_matches('>')
        .is_empty()
    {
        return false;
    }
    // Python writes `rb'a'` and `f'a'`.
    let head = before[..at].trim_end_matches(['b', 'f', 'r', 'u']);
    let head = head.trim_end();
    // In the prose of a page an accent stands behind each of the signs below as well: `(` is one of a call right behind
    // its name alone.
    if before[at..].starts_with('`') {
        let is_given = head.ends_with(['(', ',', '+']);
        return is_given && matches!(given_to(head), Some(('(', name)) if !name.is_empty());
    }
    if head.is_empty() {
        return true;
    }
    // Perl and Ruby call without a parenthesis: `unlink 'a'` and `File.write 'a', b`.
    let word = head.split_whitespace().next_back().unwrap_or(head);
    head.ends_with(['(', ',', '=', '[', '{', ':', '+'])
        || matches!(word, "rmdir" | "rmtree" | "unlink")
        || word.contains('.') && word.ends_with(goes_on) && is_called(word)
}

/// `code`, a statement, with blanks in the place of what stands in its strings.
fn without_strings(code: &str) -> String {
    let mut open = None;
    let mut calls = String::with_capacity(code.len());
    for c in code.chars() {
        if open.is_none() || open == Some(c) {
            if QUOTES.contains(&c) {
                open = open.xor(Some(c));
            }
            calls.push(c);
        } else {
            calls.extend(std::iter::repeat_n(' ', c.len_utf8()));
        }
    }
    calls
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
/// with which it opens one, or the program `rm` that it runs, `'rm -rf a'` and `['rm', 'a']`.
fn may_write(code: &str) -> bool {
    let code = code.to_ascii_lowercase();
    is_called(&code) || opens_to_write(&code, 0) || runs_rm(&code)
}

/// Whether code, in small letters, holds one of the [`SIGNS`].
fn is_called(code: &str) -> bool {
    SIGNS.iter().any(|sign| {
        code.match_indices(sign).any(|(at, _)| {
            // What is printed is written into no file.
            !["stdout.", "stderr."]
                .iter()
                .any(|to| code[..at].ends_with(to))
        })
    })
}

/// Whether code, in small letters, holds from `from` on the mode with which it opens a file to write it,
/// `open(file, 'w')`, `open(file, mode="a")`, `path.open('w')` and `open(F, ">file")`.
fn opens_to_write(code: &str, from: usize) -> bool {
    let is_a_mode = |(at, quote): (usize, &str)| {
        let at = from + at;
        let behind = &code[at + 1..];
        let ends = behind
            .bytes()
            .take(4)
            .position(|c| c == quote.as_bytes()[0]);
        let mode = &behind.as_bytes()[..ends.unwrap_or(0)];
        let writes = mode.iter().any(|c| matches!(c, b'a' | b'w' | b'x' | b'+'));
        let is_one =
            writes && mode.iter().all(|c| b"abrtwx+".contains(c)) || behind.starts_with('>');
        let before = code[from..at].trim_end();
        is_one
            && (before.ends_with('=')
                || before.ends_with(".open(")
                || before.ends_with(',') && is_given_to_an_open(&code[..at]))
    };
    let mut quotes = code[from..].match_indices(['\'', '"']);
    quotes.any(is_a_mode)
}

/// Whether what stands behind `before` is given to a call that opens a file, by its name, or to one that is not known.
/// The `x` of `text.replace(a, 'x')` and of a list is no mode.
fn is_given_to_an_open(before: &str) -> bool {
    match given_to(before) {
        Some(('(', name)) => name.contains("open") || name.contains("file"),
        Some(_) => false,
        None => true,
    }
}

/// The parenthesis or the bracket that is open at the end of `before`, with the name of the call right before it, which
/// is empty where none is. `None` where none is open within [`CALLED_MOST`] signs.
fn given_to(before: &str) -> Option<(char, &str)> {
    let mut depth = 0_usize;
    for (at, c) in before.char_indices().rev().take(CALLED_MOST) {
        match c {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth > 0 => depth -= 1,
            '(' | '[' | '{' => return Some((c, name_at_the_end(&before[..at]))),
            _ => {}
        }
    }
    None
}

/// The name with which `text` ends, with the points in it: `fs.rename`.
fn name_at_the_end(text: &str) -> &str {
    let of_a_name = |c: char| goes_on(c) || c == '.';
    &text[text.trim_end_matches(of_a_name).len()..]
}

/// Whether code, in small letters, runs the program `rm`: in a string that is given to a call or has a name, or at the
/// beginning of a command. The words of a table and those of a page name it alone.
fn runs_rm(code: &str) -> bool {
    let named = code.match_indices("rm").filter_map(|(at, _)| {
        let (before, behind) = (&code[..at], &code[at + 2..]);
        let is_begun = before.ends_with(['\'', '"']) && behind.starts_with(['\'', '"', ' ']);
        let is_one = is_begun || !before.ends_with(goes_on) && behind.starts_with(" -");
        is_one.then_some((at, is_begun))
    });
    named.take(NAMED_MOST).any(|(at, is_begun)| {
        let before = &code[begins(code, at)..at];
        let Some(open) = open_string(before) else {
            let before = before.trim_end();
            return is_begun
                || before.is_empty()
                || before.ends_with(['&', '|', '(', '{'])
                || before.ends_with("sudo");
        };
        let head = before[..open].trim_end_matches(['b', 'f', 'r', 'u']);
        let head = head.trim_end_matches([' ', '[']);
        let call = head.strip_suffix('(');
        let runs = |call: &str| {
            let name = name_at_the_end(call);
            let name = name.rsplit('.').next().unwrap_or(name);
            !name.is_empty() && !NO_RUNS.contains(&name)
        };
        head.ends_with('=') || call.is_some_and(runs)
    })
}

#[cfg(test)]
mod tests;
