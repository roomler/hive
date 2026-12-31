//! The file of the sanitizer: `sanitizer.toml` in the home, what it looks for and what no call may do beside
//! what ships with Hive (`docs/concepts/sanitizer.md`).
//!
//! ```toml
//! # ~/.hive/sanitizer.toml
//! [[pattern]]
//! name = "internal-api-token"
//! match = 'itk_[A-Za-z0-9]{32}'
//!
//! [deny]
//! read = ["**/customers.csv"]
//! execute = ["kubectl get secret"]
//!
//! [[allow]]                              # written by `hive sanitize --allow`
//! pattern = "connection-string"
//! print = "5a9563c35b91025370af094b7a812fa0ac8bd85ac6c5edcf70c58b0e2342e07a"
//! at = "2026-12-24T22:40:00.000Z"
//! note = "the database of the tests"
//!
//! [[allow_file]]                         # a file of one project that its sessions may read
//! path = "/srv/shop/.env.test"
//! project = "019af463-8f9b-7001-8203-040506070809"
//! at = "2026-12-24T22:40:00.000Z"
//! note = "the settings of the tests"
//! ```
//!
//! # Rules of the file
//!
//! - **The file only adds**, but for `[[allow]]` and `[[allow_file]]`. What ships with Hive holds in every project, and
//!   no other key takes any of it away.
//! - A `[[pattern]]` has a `name`, unique in the file and none that ships with Hive, and a `match`: the form of the
//!   secret, which begins with signs that stand for themselves and has an end ([`Form`]). It is a small part of what
//!   a regular expression writes, and the problem says what does not read.
//! - `deny.read` names paths that no call may read, each beginning with `**/`, with `~/` or at the root
//!   ([`DeniedPath`]).
//! - `deny.execute` names commands that no call may run, each by its program and its first words
//!   ([`DeniedCommand`]).
//! - An `[[allow]]` is a text of which the person said that it is no secret, though a pattern takes it for one: by the
//!   name of the pattern and by its print ([`TextPrint`]), never as it is, with the time at which the person said it
//!   and a note. One without a time does not hold, since nobody can say when it was allowed, and so whether it was.
//! - An `[[allow_file]]` is one file that a rule of Hive keeps from a session and that the sessions of one project may
//!   read, since the person said that it holds no secret: by its whole path, letter for letter ([`AllowedPath`]), and by
//!   the id of the project, with the time and a note as a text has them. Of most rules no file can be allowed, and an
//!   entry with such a path is a problem.
//! - **Each entry stands by itself.** One that reads holds, and one that does not is a problem at its line and takes
//!   none of the others away: a file that added less than it says, without a word, would be worse than none.
//! - **What the file costs has an end**: a text is searched by its patterns, and a call is held against its paths and
//!   its commands, while a session waits. So there are [`PATTERNS`], [`PATHS`] and [`COMMANDS`] at the most, and
//!   what they take together is bounded by [`COST`] and [`NAMES`]. It allows [`ALLOWED`] texts and [`FILES`] files at
//!   the most. An entry past a bound is a problem as any other.
//! - **A file that does not read at all is no empty one.** Whoever takes what the file adds is told so
//!   ([`in_force`]), and holds back what nobody can check.
//! - **A project has no such file yet.** One that stands in the folder of a project is a problem, and nothing of it
//!   holds.
//!
//! The forms, the paths and the commands are read by the crate of the rules, which searches by them, so that the
//! check of a file and the search never disagree on what reads.
//!
//! The schema for editors, `hive-sanitizer.schema.json`, refuses what one key alone says: a key that the
//! file does not know, a name that is none, and an empty text. The rest is the load's.

use std::fmt;

use hive_core::handle::PatternName;
use hive_core::id::ProjectId;
use hive_core::time::Timestamp;
use hive_rules::sanitizer::denied::{AllowedPath, DeniedCommand, DeniedPath};
use hive_rules::sanitizer::patterns::{Form, Patterns, TextPrint};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{FilePath, Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern as FilePattern};
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};

/// The kind of the file of the sanitizer.
#[derive(Clone, Copy, Debug, Default)]
pub struct SanitizerKind;

/// The name of the file, at the top of the home.
pub const FILE: &str = "sanitizer.toml";

/// Where the file stands, and where one is looked for to say that Hive takes none.
const PLACES: &[FilePattern] = &[
    FilePattern {
        scope: Scope::Installation,
        glob: FILE,
    },
    FilePattern {
        scope: Scope::Project,
        glob: FILE,
    },
];

/// The most patterns that the file adds.
pub const PATTERNS: usize = 64;

/// The most paths that it denies.
pub const PATHS: usize = 64;

/// The most commands that it denies.
pub const COMMANDS: usize = 64;

/// The most that its patterns take together for each byte of a text ([`Form::cost`]): less than 40 ms for 100 KB on a
/// usual machine, beside what the patterns that ship with Hive take.
pub const COST: usize = 1536;

/// The most names of its paths together, with the signs for any signs in them ([`DeniedPath::steps`]).
pub const NAMES: usize = 512;

/// The most texts that it allows.
pub const ALLOWED: usize = 256;

/// The most files that it allows.
pub const FILES: usize = 64;

/// The most bytes of the note of a text or a file that it allows.
pub const NOTE: usize = 256;

/// The most entries of one list that are read. A file can hold tens of thousands, and each that does not hold would be a
/// problem of its own.
const READ: usize = 512;

/// The most entries that say why they do not hold.
const SAID: usize = 64;

/// The file as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SanitizerFile {
    /// The patterns that it adds.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub pattern: Vec<PatternEntry>,
    /// What no call may do.
    #[serde(default)]
    pub deny: DenyEntry,
    /// The texts that are no secret.
    #[serde(default)]
    #[schemars(length(max = 256))]
    pub allow: Vec<AllowEntry>,
    /// The files that hold no secret, though a rule keeps them from a session.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub allow_file: Vec<AllowFileEntry>,
}

/// A `[[pattern]]` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatternEntry {
    /// Its name, unique in its file, which stands in the place of what it finds.
    #[schemars(with = "PatternName")]
    pub name: String,
    /// The form of the secret, as `itk_[A-Za-z0-9]{32}`.
    #[serde(rename = "match")]
    #[schemars(length(min = 1))]
    pub form: String,
}

/// The table `[deny]` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DenyEntry {
    /// Paths that no call may read, as `**/customers.csv`.
    #[serde(default)]
    #[schemars(length(max = 64), inner(length(min = 1, max = 256)))]
    pub read: Vec<String>,
    /// Commands that no call may run, each by its first words, as `kubectl get secret`.
    #[serde(default)]
    #[schemars(length(max = 64), inner(length(min = 1, max = 256)))]
    pub execute: Vec<String>,
}

/// An `[[allow]]` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllowEntry {
    /// The pattern that takes the text for a secret.
    #[schemars(with = "PatternName")]
    pub pattern: String,
    /// The print of the text under the key of the home.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub print: String,
    /// When the person allowed it, as `2026-12-24T22:40:00.000Z`. The command writes it. An entry that has none is
    /// read, so that its problem can say how one comes by it.
    #[schemars(with = "Timestamp")]
    pub at: Option<String>,
    /// What it is, for whoever reads the file.
    #[schemars(length(min = 1, max = 256))]
    pub note: String,
}

/// An `[[allow_file]]` as it is written.
//
// Each key has to stand in it. An entry that lacks one is read all the same, so that its problem can say what to write and
// it takes no other entry away.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllowFileEntry {
    /// The whole path of the file, as the system spells it.
    #[schemars(with = "String", length(min = 1, max = 1024))]
    pub path: Option<String>,
    /// The project whose sessions may read it, by its id.
    #[schemars(with = "ProjectId")]
    pub project: Option<String>,
    /// When the person allowed it, as `2026-12-24T22:40:00.000Z`. The command writes it. An entry that has none is
    /// read, so that its problem can say so.
    #[schemars(with = "Timestamp")]
    pub at: Option<String>,
    /// What it is, for whoever reads the file.
    #[schemars(with = "String", length(min = 1, max = 256))]
    pub note: Option<String>,
}

/// A text of which the person said that it is no secret.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AllowedText {
    /// The pattern that takes it for one.
    pub pattern: PatternName,
    /// Its print under the key of the home.
    pub print: TextPrint,
    /// When the person said it.
    pub at: Timestamp,
    /// What it is, in the words of the entry.
    pub note: String,
    /// The line at which its entry begins.
    pub line: u32,
}

/// A file of which the person said that the sessions of a project may read it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AllowedFile {
    /// Its path.
    pub path: AllowedPath,
    /// The project.
    pub project: ProjectId,
    /// When the person said it.
    pub at: Timestamp,
    /// What it is, in the words of the entry.
    pub note: String,
    /// The line at which its entry begins.
    pub line: u32,
}

/// The file of the sanitizer as the registry loaded it: each entry that reads.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SanitizerDefinition {
    /// The patterns that it adds, in their order.
    pub patterns: Vec<(PatternName, Form)>,
    /// The paths that no call may read.
    pub read: Vec<DeniedPath>,
    /// The commands that no call may run.
    pub execute: Vec<DeniedCommand>,
    /// The texts that are no secret.
    pub allowed: Vec<AllowedText>,
    /// The files that a session may read.
    pub files: Vec<AllowedFile>,
    /// Why the other entries do not hold, each at its line. Of more than a few dozen the last says how many more there
    /// are.
    pub problems: Vec<Problem>,
}

/// The entries of the file as they are read, one after the other.
struct Reading<'f> {
    file: &'f FileOf<'f>,
    made: SanitizerDefinition,
    /// How many problems there are, of which the first [`SAID`] stand in what is made.
    said: usize,
}

impl Reading<'_> {
    fn says(&mut self, at: &str, code: Code, why: impl fmt::Display) {
        self.said += 1;
        if self.said <= SAID {
            let problem = self.file.problem(at, code, why.to_string());
            self.made.problems.push(problem);
        }
    }

    /// The first [`READ`] of the `entries` of a list, each with its place. Where there are more, the first that is left
    /// out says so.
    fn each<'e, T>(
        &mut self,
        list: &str,
        entries: &'e [T],
    ) -> impl Iterator<Item = (usize, String, &'e T)> + use<'e, T> {
        if entries.len() > READ {
            let why = format!("the first {READ} of a list are read, and none from here on counts");
            self.says(&Places::item(list, READ), Code::WrongValue, why);
        }
        let list = list.to_owned();
        let entries = entries.iter().take(READ).enumerate();
        entries.map(move |(index, entry)| (index, Places::item(&list, index), entry))
    }

    /// What was made, which says how many problems are left out.
    fn ends(mut self) -> SanitizerDefinition {
        if let Some(more @ 1..) = self.said.checked_sub(SAID) {
            let why = format!("{more} more problems stand in the file, which are not listed");
            let problem = self.file.problem("", Code::WrongValue, why);
            self.made.problems.push(problem);
        }
        self.made
    }

    fn patterns(&mut self, entries: &[PatternEntry]) {
        let mut cost = 0;
        for (index, at, entry) in self.each("pattern", entries) {
            let named = Places::key(&at, "name");
            let before = self.said;
            if entries[..index].iter().any(|one| one.name == entry.name) {
                let why = "each pattern of the file has a name of its own";
                self.says(&named, Code::DuplicateName, why);
            } else if Patterns::names().contains(&entry.name.as_str()) {
                let why =
                    "a pattern that ships with Hive has this name, and holds beside every other";
                self.says(&named, Code::DuplicateName, why);
            }
            let name = entry.name.parse::<PatternName>();
            if name.is_err() {
                let why = "a pattern's name is a name: 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first";
                self.says(&named, Code::WrongValue, why);
            }
            let form = entry.form.parse::<Form>();
            let matched = Places::key(&at, "match");
            if let Err(why) = &form {
                self.says(&matched, Code::BadPattern, why);
            }
            let (Ok(name), Ok(form), true) = (name, form, before == self.said) else {
                continue;
            };
            if self.made.patterns.len() == PATTERNS {
                self.says(&at, Code::WrongValue, over(PATTERNS, "patterns"));
            } else if cost + form.cost() > COST {
                let why = "a search for this pattern and for those before it would take too long: fewer parts, counts that are closer together, as `{32}` or `{30,34}`, and more signs that stand for themselves at the beginning make it shorter";
                self.says(&matched, Code::WrongValue, why);
            } else {
                cost += form.cost();
                self.made.patterns.push((name, form));
            }
        }
    }

    fn paths(&mut self, entries: &[String]) {
        let list = Places::key("deny", "read");
        let mut names = 0;
        for (_, at, entry) in self.each(&list, entries) {
            match entry.parse::<DeniedPath>() {
                Err(why) => self.says(&at, Code::BadPattern, why),
                Ok(_) if self.made.read.len() == PATHS => {
                    self.says(&at, Code::WrongValue, over(PATHS, "paths"));
                }
                Ok(path) if names + path.steps() > NAMES => {
                    let why = "to hold a call against this path and those before it would take too long: fewer names between the slashes and fewer `*` make it shorter";
                    self.says(&at, Code::WrongValue, why);
                }
                Ok(path) => {
                    names += path.steps();
                    self.made.read.push(path);
                }
            }
        }
    }

    fn commands(&mut self, entries: &[String]) {
        let list = Places::key("deny", "execute");
        for (_, at, entry) in self.each(&list, entries) {
            match entry.parse::<DeniedCommand>() {
                Err(why) => self.says(&at, Code::WrongValue, why),
                Ok(_) if self.made.execute.len() == COMMANDS => {
                    self.says(&at, Code::WrongValue, over(COMMANDS, "commands"));
                }
                Ok(command) => self.made.execute.push(command),
            }
        }
    }

    fn texts(&mut self, entries: &[AllowEntry]) {
        for (_, at, entry) in self.each("allow", entries) {
            let before = self.said;
            let pattern = entry.pattern.parse::<PatternName>();
            if pattern.is_err() {
                let why = "no pattern has such a name";
                self.says(&Places::key(&at, "pattern"), Code::WrongValue, why);
            }
            let print = entry.print.parse::<TextPrint>();
            if let Err(why) = &print {
                self.says(&Places::key(&at, "print"), Code::WrongValue, why);
            }
            self.note(&at, &entry.note, "text");
            let untimed = "it has no `at`, the time at which it was allowed, so it allows nothing: `hive sanitize <file> --allow <line:character> --note <words>` allows a text and writes the time";
            let said = self.time(&at, entry.at.as_deref(), untimed);
            let (Ok(pattern), Ok(print), Some(said), true) =
                (pattern, print, said, before == self.said)
            else {
                continue;
            };
            if self.made.allowed.len() == ALLOWED {
                self.says(&at, Code::WrongValue, over(ALLOWED, "allowed texts"));
            } else {
                let one = AllowedText {
                    pattern,
                    print,
                    at: said,
                    note: entry.note.clone(),
                    line: self.file.problem(&at, Code::WrongValue, "").line,
                };
                self.made.allowed.push(one);
            }
        }
    }

    fn files(&mut self, entries: &[AllowFileEntry]) {
        for (_, at, entry) in self.each("allow_file", entries) {
            let before = self.said;
            let whole = "it has no `path`, the whole path of the file";
            let path = self.has(&at, entry.path.as_deref(), whole);
            let path = path.and_then(|path| match path.parse::<AllowedPath>() {
                Ok(path) => Some(path),
                Err(why) => {
                    self.says(&Places::key(&at, "path"), Code::WrongValue, why);
                    None
                }
            });
            let whose = "it has no `project`, the project whose sessions may read the file: the `id` that stands in `.hive/project.toml` of the project";
            let project = self.has(&at, entry.project.as_deref(), whose);
            let project = project.and_then(|project| {
                let id = project.parse::<ProjectId>().ok();
                if id.is_none() {
                    let why = "it is no id of a project: write the `id` that stands in `.hive/project.toml` of the project. A name can go to another project";
                    self.says(&Places::key(&at, "project"), Code::WrongValue, why);
                }
                id
            });
            let unnamed = "it has no `note`, the words that say what the file is";
            let note = self.has(&at, entry.note.as_deref(), unnamed);
            if let Some(note) = note {
                self.note(&at, note, "file");
            }
            let untimed = "it has no `at`, the time at which it was allowed, so it allows nothing: `hive sanitize <file> --allow-file --project <project> --note <words>` allows a file and writes the time";
            let said = self.time(&at, entry.at.as_deref(), untimed);
            let (Some(path), Some(project), Some(note), Some(said), true) =
                (path, project, note, said, before == self.said)
            else {
                continue;
            };
            if self.made.files.len() == FILES {
                self.says(&at, Code::WrongValue, over(FILES, "allowed files"));
            } else {
                let one = AllowedFile {
                    path,
                    project,
                    at: said,
                    note: note.to_owned(),
                    line: self.file.problem(&at, Code::WrongValue, "").line,
                };
                self.made.files.push(one);
            }
        }
    }

    /// `value`, or `None` where the entry `at` has none, which `why` says then.
    fn has<'v>(&mut self, at: &str, value: Option<&'v str>, why: &str) -> Option<&'v str> {
        if value.is_none() {
            self.says(at, Code::MissingKey, why);
        }
        value
    }

    /// Says where the `note` of the entry `at` is none, which allows a `what`.
    fn note(&mut self, at: &str, note: &str, what: &str) {
        if note.trim().is_empty() || note.len() > NOTE {
            let why = format!("a note says what the {what} is, in {NOTE} bytes at the most");
            self.says(&Places::key(at, "note"), Code::WrongValue, why);
        }
    }

    /// The time `said` of the entry `at`, or `None` and why it has none: by `untimed` where nothing is said.
    fn time(&mut self, at: &str, said: Option<&str>, untimed: &str) -> Option<Timestamp> {
        let Some(said) = said else {
            self.says(at, Code::MissingKey, untimed);
            return None;
        };
        let time = said.parse::<Timestamp>();
        if let Err(why) = &time {
            let why = format!("it is no time as the command writes it: {why}");
            self.says(&Places::key(at, "at"), Code::WrongValue, why);
        }
        time.ok()
    }
}

/// The words for an entry past `most` of `what`.
fn over(most: usize, what: &str) -> String {
    format!(
        "the file holds {most} {what} at the most, and this one is past them, so it does not count"
    )
}

impl Kind for SanitizerKind {
    type Fields = SanitizerFile;
    type Definition = SanitizerDefinition;
    const NAME: &'static str = "sanitizer";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: PLACES,
        }
    }

    fn make(
        &self,
        fields: SanitizerFile,
        file: &FileOf<'_>,
    ) -> Result<SanitizerDefinition, Vec<Problem>> {
        if !matches!(file.origin, Origin::Root(Root::Home(_))) {
            let why = "Hive takes no such file of a project yet, and nothing of it holds: what it says can stand in `sanitizer.toml` at the top of `~/.hive/`, where it holds in every project";
            return Err(vec![file.problem("", Code::NotBuilt, why)]);
        }
        let mut reading = Reading {
            file,
            made: SanitizerDefinition::default(),
            said: 0,
        };
        reading.patterns(&fields.pattern);
        reading.paths(&fields.deny.read);
        reading.commands(&fields.deny.execute);
        reading.texts(&fields.allow);
        reading.files(&fields.allow_file);
        Ok(reading.ends())
    }

    /// The entries that do not hold, though the file loads.
    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        for one in snapshot.all::<Self>() {
            problems.extend(one.definition.problems.iter().cloned());
        }
    }
}

/// What the file of the home adds, and whether it reads now.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InForce {
    /// What it added as it loaded last, and nothing where it never did.
    pub adds: SanitizerDefinition,
    /// The line at which it does not read, or `None` where it does and where none stands there.
    pub unread: Option<u32>,
}

/// What the file of the home adds by this snapshot. A home without the file adds nothing. One whose file does not
/// read says so, since nobody knows what it was meant to add.
pub fn in_force(snapshot: &Snapshot) -> InForce {
    let path = FilePath::new(FILE).unwrap_or_else(|| unreachable!("{FILE} is a path"));
    let mut force = InForce::default();
    for root in snapshot.roots() {
        let Root::Home(folder) = root else {
            continue;
        };
        let folder = folder.display().to_string();
        let origin = Origin::Root(root.clone());
        if let Some(loaded) = snapshot.find::<SanitizerKind>(&origin, &path) {
            force.adds = loaded.definition.clone();
        }
        // As a problem names the file, also where nothing of it could be read. A folder that could not be listed
        // can hold one.
        let named = snapshot.problem(&origin, &path, "", Code::Unreadable, "");
        let is_seen = snapshot.shown(&origin, &path).is_some();
        // Those of the entries stand in the definition, and any other is of a text that did not load.
        let mut unread = snapshot.problems().iter().filter(|one| {
            one.file == named.file && !force.adds.problems.contains(one)
                || !is_seen && one.file == folder && one.code == Code::Unreadable
        });
        force.unread = unread.next().map(|one| one.line);
    }
    force
}

#[cfg(test)]
mod tests;
