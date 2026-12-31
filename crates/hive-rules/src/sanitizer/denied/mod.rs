//! What a call may not do since it would show a secret: read a file that holds secrets by convention, or
//! print the environment (`docs/concepts/sanitizer.md`, a tool call about to run). This is a pure core of
//! the nightly mutation lane (B23).
//!
//! A file that is never read exposes nothing, so such a call is refused before it runs. It is judged by
//! the words of the call alone, and no file is looked at:
//!
//! - **The harness's own tool that reads**, by the paths of its input.
//! - **A command**, by its program and its words ([`Denied::command`]): one of the programs that show what
//!   they read (`programs.rs`, the one table of them) with a denied path among its files or at its `<`, and one
//!   that prints the environment, or a variable whose name says that it is a secret (`variables.rs`). What a
//!   program looks for is no file, and neither is one that it leaves out.
//!   The commands of a text are read as the rule on the answers reads them, so a message of a commit that
//!   holds the words of one is none.
//!
//! **What does not show the value passes**, since work with a secret is what the vault wants: a program
//! that takes a file with settings (`--env-file .env`), `source .env`, a copy, a removal, a search that says
//! only whether or where something was found, and a command whose output goes into a file (`goes.rs`). So does what no rule names: a script, an alias, a path in a
//! variable or through a pipe, a sign for any file (`cat .e*`), a program that shows a file and is not on the
//! table. What such a call gives is searched as every result is.
//!
//! **A call that is too long to be read** says nothing of what it shows ([`Judged::Unread`]): a command of which more
//! than 16 KiB count, and so long an input of a tool that reads. Of a command the file that a here-document writes
//! does not count (`guard/answers/bodies.rs`).
//!
//! **A call is judged before the list is asked about it** ([`Denied::judges`]). Each word of it that can be a path
//! is held against each path that is denied, which can take longer than the few milliseconds of an ask, and an ask
//! that is late holds up those of every other session.
//!
//! A refusal names the path or the command of the rule and nothing of the call, which could hold a value.
//!
//! **The person can allow one file** (`allowed.rs`). The tools of the harness that read a file are given it then where
//! they name it by its whole path, and every other call is judged as before.

use std::cell::RefCell;

use hive_core::event::tool::ToolClass;
use serde_json::Value;
use serde_json::value::RawValue;

use crate::contract::Subject;
use crate::guard::answers::commands::{
    Dialect, Judge, Looked, Place, Quote, READ_MOST, Simple, in_input,
};
use crate::guard::halves::made_whole;

mod allowed;
mod commands;
mod goes;
mod paths;
mod programs;
mod variables;

#[cfg(test)]
mod tests;

use allowed::can_be_lifted;
pub use allowed::{ALLOWED_MOST, AllowedPath, GIVEN, LIFTED, Lifted, NotAllowed};
pub use commands::{DeniedCommand, NoCommand};
use goes::{into_a_file, is_put_away};
pub use paths::{DeniedPath, NoPath};
use paths::{HiveHomes, Written, written};
use programs::shown;
use variables::{is_of_a_secret, prints_a_secret, prints_its_words};

/// The files that hold secrets by convention.
pub const PATHS: &[&str] = &[
    "**/.env",
    "**/.env.*",
    "**/*.pem",
    "**/*.key",
    "**/*.p12",
    "**/*.pfx",
    "**/*.ppk",
    "**/*.jks",
    "**/*.kdbx",
    "**/id_rsa",
    "**/id_dsa",
    "**/id_ecdsa",
    "**/id_ecdsa_sk",
    "**/id_ed25519",
    "**/id_ed25519_sk",
    "**/.gnupg/secring.gpg",
    "**/.netrc",
    "**/_netrc",
    "**/.pgpass",
    "**/pgpass.conf",
    "**/.my.cnf",
    "**/.pypirc",
    "**/.git-credentials",
    "**/.vault-token",
    "**/.aws/credentials",
    "**/.azure/accesstokens.json",
    "**/.azure/msal_token_cache.*",
    "**/.docker/config.json",
    "**/.kube/config",
    "**/.config/gh/hosts.yml",
    "**/.config/gcloud/application_default_credentials.json",
    "**/.config/gcloud/credentials.db",
    "**/.cargo/credentials",
    "**/.cargo/credentials.toml",
    "**/.terraform.d/credentials.tfrc.json",
    "**/.codex/auth.json",
    "**/credentials.json",
    "**/.credentials.json",
    "**/.hive/api.json",
    "**/.hive/export.toml",
    "**/.hive/hook-key.json",
    "**/.hive/sessions/*/keeper.json",
    "**/.hive/setup/claude/*/after.json",
    "**/.hive/setup/claude/*/before.json",
    "**/.hive/vault/key.txt",
    "~/.npmrc",
    "/etc/shadow",
    "/proc/*/environ",
];

/// How the name of a file ends that says what belongs into a `.env`, and holds no secret: `.env.example`,
/// `.env.local.example`.
const EXAMPLES: [&str; 7] = [
    ".d.ts",
    ".defaults",
    ".dist",
    ".example",
    ".sample",
    ".schema",
    ".template",
];

/// The usual names of a `.pem` that holds certificates, which everybody may read, and no key.
const CERTIFICATES: [&str; 4] = ["ca", "cert", "chain", "fullchain"];

/// The commands that print the environment. Given a word that is no option each does something else, but for
/// `printenv`, which prints the variables that it is given.
pub const COMMANDS: &[&str] = &["env", "printenv", "set", "export", "declare", "typeset"];

/// The commands of PowerShell that list its drive of the environment, or show a variable on it.
const LISTS: [&str; 10] = [
    "cat",
    "dir",
    "gc",
    "gci",
    "get-childitem",
    "get-content",
    "get-item",
    "gi",
    "ls",
    "type",
];

/// What no call may read and run.
#[derive(Clone, Debug)]
pub struct Denied {
    /// The paths that ship with Hive, but for the names beside them that hold no secret.
    shipped: Vec<DeniedPath>,
    /// The paths that the person adds.
    added: Vec<DeniedPath>,
    /// The commands that they add, by their first words.
    commands: Vec<Vec<String>>,
    /// The homes of Hive, in which its own keys lie.
    homes: HiveHomes,
}

/// Why a call does not run as it is. Its words are those of the rule, and none of the call.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// It reads a file that this path names.
    Reads(DeniedPath),
    /// The same, where the person allowed a file that this path names and that is given to a call which names it as it
    /// has to be named ([`Lifted`]).
    ReadsBeside(DeniedPath),
    /// It runs this command, which prints the environment.
    Runs(String),
    /// It runs this command, which the person denied.
    Denied(String),
}

/// What a call shows, as it was judged before the list is asked about it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Judged {
    /// Nobody judged it.
    Nobody,
    /// It shows nothing that is denied, as far as its words say.
    Passes,
    /// It is refused.
    Refused(Refused),
    /// It is too long to be read, so it may show either.
    Unread,
}

/// A command as it was read from the text of a call: a program, the words that it was given, what it reads from its
/// standard input, and where what it prints goes.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ran<'a> {
    /// The name of the program, in small letters, without its folder and without `.exe`. It is empty where
    /// a shell reads the files itself, `$(<file)`, and where they are given to a group.
    pub program: &'a str,
    /// The word that names it, as the text has it.
    pub word: &'a str,
    /// How that word is quoted, where PowerShell takes it for a value and runs nothing.
    pub value: Option<Quote>,
    /// Its words.
    pub words: &'a [&'a str],
    /// What stands behind `<`.
    pub reads: &'a [&'a str],
    /// What stands behind `<<<`.
    pub given: &'a [&'a str],
    /// What stands behind `>` and `>>`.
    pub writes: &'a [&'a str],
    /// The text behind the command, with the sign that ends it: `| sort`.
    pub behind: &'a str,
    /// Whether PowerShell keeps in a variable what it says.
    pub kept: bool,
    /// Where it stands in a text of PowerShell.
    pub place: Place,
}

impl Denied {
    /// What ships with Hive, and `paths` and `commands`, each by its first words.
    pub fn new(
        paths: impl IntoIterator<Item = DeniedPath>,
        commands: impl IntoIterator<Item = DeniedCommand>,
    ) -> Self {
        Self {
            shipped: shipped(),
            added: paths.into_iter().collect(),
            commands: commands.into_iter().map(|command| command.0).collect(),
            homes: HiveHomes::default(),
        }
    }

    /// The same, with the files of the home of Hive that hold a token or a key, wherever that home stands and
    /// whatever its name is: `homes` are the whole paths by which it is known. What ships names those of a home
    /// `.hive` alone.
    #[must_use]
    pub fn in_homes(self, homes: &[&str]) -> Self {
        Self {
            homes: HiveHomes::at(homes),
            ..self
        }
    }

    /// What the call that `subject` is shows. What is no call of a tool of a known class passes.
    pub fn judges(&self, subject: &Subject) -> Judged {
        self.judges_beside(subject, Lifted::NONE)
    }

    /// The same, where the person allowed the files of `lifted`.
    pub fn judges_beside(&self, subject: &Subject, lifted: Lifted<'_>) -> Judged {
        let Subject::ToolCall {
            tool,
            class: Some(class),
            input,
        } = subject
        else {
            return Judged::Passes;
        };
        match self.call_beside(tool.as_str(), class, input, lifted) {
            Judged::Refused(Refused::Reads(rule))
                if lifted.has_one_of(&rule, |file| self.can_be_allowed(file)) =>
            {
                Judged::Refused(Refused::ReadsBeside(rule))
            }
            judged => judged,
        }
    }

    /// What a call of a tool shows: of one that runs what it is given the commands of its `input` say it, and
    /// of one of the class of those that read, or of a connector whose name says that it reads, the paths.
    pub fn call(&self, tool: &str, class: &ToolClass, input: &RawValue) -> Judged {
        self.call_beside(tool, class, input, Lifted::NONE)
    }

    /// The same, where the person allowed the files of `lifted`, of which the tools of [`GIVEN`] alone are given one.
    fn call_beside(
        &self,
        tool: &str,
        class: &ToolClass,
        input: &RawValue,
        lifted: Lifted<'_>,
    ) -> Judged {
        let reads = match class {
            ToolClass::Execute => {
                let first = First {
                    denied: self,
                    refused: RefCell::new(None),
                };
                let looked = in_input(input, Dialect::of_the_tool(tool), &first);
                return match first.refused.into_inner() {
                    Some(refused) => Judged::Refused(refused),
                    None if looked == Looked::NotRead => Judged::Unread,
                    None => Judged::Passes,
                };
            }
            ToolClass::Read => true,
            ToolClass::Connector(_) => says_that_it_reads(tool),
            ToolClass::Write | ToolClass::Network | ToolClass::Browser | ToolClass::Delegate => {
                false
            }
        };
        if !reads {
            return Judged::Passes;
        }
        if input.get().len() > READ_MOST {
            return Judged::Unread;
        }
        // One nested deeper than the reader of JSON goes is not read either.
        let Ok(input) = serde_json::from_str(&made_whole(input.get())) else {
            return Judged::Unread;
        };
        if *class == ToolClass::Read && is_a_search_for_names(&input) {
            return Judged::Passes;
        }
        // The one member of a tool of the harness that can hold the path of an allowed file. What stands beside it is
        // judged as ever.
        let mut given = GIVEN.iter().filter(|_| *class == ToolClass::Read);
        let given = given.find(|(name, _)| *name == tool);
        let given = given.map(|(_, member)| *member);
        let is_given = |member: &str, value: &Value| {
            given == Some(member)
                && (value.as_str())
                    .is_some_and(|text| self.can_be_allowed(text) && lifted.lets(text))
        };
        let refused = match &input {
            Value::Object(members) => (members.iter()).find_map(|(name, value)| {
                let refused = self.member(name, value, false)?;
                (!is_given(name, value)).then_some(refused)
            }),
            value => self.within(value, false),
        };
        refused.map_or(Judged::Passes, Judged::Refused)
    }

    /// The first path in `value` that is denied. Where `named`, the member that holds it says that it is a path.
    fn within(&self, value: &Value, named: bool) -> Option<Refused> {
        match value {
            Value::String(text) if named => self.path(text),
            Value::Array(values) => values.iter().find_map(|value| self.within(value, named)),
            Value::Object(members) => {
                (members.iter()).find_map(|(name, value)| self.member(name, value, named))
            }
            _ => None,
        }
    }

    /// The same of the member `name` with `value`, which stands in one that is `named`.
    fn member(&self, name: &str, value: &Value, named: bool) -> Option<Refused> {
        match value {
            Value::String(text) if name.contains("glob") => (globs(text))
                .filter(|glob| !leaves_out(glob))
                .find_map(|glob| self.path(glob)),
            value => self.within(value, named || is_of_a_path(name)),
        }
    }

    /// Why a read of the path `text`, or of one that it stands for, is refused.
    pub fn path(&self, text: &str) -> Option<Refused> {
        // Each path of [`PATHS`] has one of these signs, and a word of a call seldom has.
        let can_be_shipped = text.contains(['.', '_', '/', '\\']);
        if !can_be_shipped && self.added.is_empty() {
            return None;
        }
        written(text).find_map(|path| {
            let added = self.added.iter().find(|denied| denied.names(&path));
            let denied = added.or_else(|| {
                let mut shipped = self.shipped.iter().filter(|_| can_be_shipped);
                let shipped = shipped.find(|denied| denied.names(&path));
                shipped.filter(|_| !holds_no_secret(&path))
            });
            let denied = denied.cloned().or_else(|| self.homes.denied(&path));
            denied.map(Refused::Reads)
        })
    }

    /// Whether the person can allow the file at the path `text`: each rule that names it can be lifted, no path that they
    /// added does, and it lies in no home of Hive, also in one that is known by its place alone.
    pub fn can_be_allowed(&self, text: &str) -> bool {
        written(text).all(|path| {
            let mut shipped = self.shipped.iter().filter(|rule| rule.names(&path));
            shipped.all(can_be_lifted)
                && !self.added.iter().any(|rule| rule.names(&path))
                && !self.homes.hold(&path)
        })
    }

    /// Why a command is refused.
    pub fn command(&self, ran: Ran<'_>) -> Option<Refused> {
        // `foreach ($line in Get-Content .env)` runs what stands behind the `in`.
        if let [first, program, words @ ..] = ran.words
            && ran.program.starts_with('$')
            && first.eq_ignore_ascii_case("in")
        {
            let program = &program.to_lowercase();
            return self.refused(Ran {
                program,
                words,
                ..ran
            });
        }
        self.refused(ran)
    }

    fn refused(&self, ran: Ran<'_>) -> Option<Refused> {
        // What the person denied goes first: the words for a command that prints the environment name another way to use
        // the same one.
        let denied = (self.commands.iter())
            .filter(|_| ran.value.is_none())
            .find(|words| {
                words[0] == ran.program && (words.len() == 1 || follow(&words[1..], ran.words))
            });
        if let Some(denied) = denied {
            return Some(Refused::Denied(denied.join(" ")));
        }
        if let Some(form) = prints_a_secret(ran) {
            return Some(Refused::Runs(form));
        }
        if ran.value.is_some() {
            return None;
        }
        self.runs(ran).or_else(|| self.shows(ran))
    }

    /// Whether the command prints the environment.
    fn runs(&self, ran: Ran<'_>) -> Option<Refused> {
        let is_shown = |word: &&str| {
            word.split_at_checked(4).is_some_and(|(drive, name)| {
                let name = name.trim_matches(['/', '\\']);
                drive.eq_ignore_ascii_case("env:")
                    && (name.is_empty() || name.contains(['*', '?']) || is_of_a_secret(name))
            })
        };
        if into_a_file(ran) {
            return None;
        }
        if LISTS.contains(&ran.program) && ran.words.iter().any(is_shown) {
            return Some(Refused::Runs(format!("{} env:", ran.program)));
        }
        let is_one = COMMANDS.contains(&ran.program) && prints(ran.program, ran.words);
        is_one.then(|| Refused::Runs(ran.program.to_owned()))
    }

    /// Whether the command shows a file that is denied.
    fn shows(&self, ran: Ran<'_>) -> Option<Refused> {
        if into_a_file(ran) {
            return None;
        }
        let files = if ran.program.is_empty() {
            Vec::new()
        } else {
            shown(ran.program, ran.words)?
        };
        let files = files.into_iter().filter(|word| !leaves_out(word));
        let refused = ran.reads.iter().copied().chain(files).find_map(|word| {
            // `git show main:.env`, and `Get-Content .env,.env.local`.
            let behind = (ran.program == "git").then(|| word.rsplit(':').next());
            let parts = (word.contains(',') && !word.contains('{')).then(|| word.split(','));
            let parts = parts.into_iter().flatten();
            (std::iter::once(word).chain(behind.flatten()).chain(parts))
                .find_map(|word| self.path(word))
        });
        refused.filter(|_| !is_put_away(ran))
    }
}

/// The rules of [`PATHS`].
fn shipped() -> Vec<DeniedPath> {
    let shipped = PATHS.iter().map(|path| {
        path.parse()
            .unwrap_or_else(|why| unreachable!("{path} is a path: {why:?}"))
    });
    shipped.collect()
}

/// The first command of a text that is refused.
struct First<'a> {
    denied: &'a Denied,
    refused: RefCell<Option<Refused>>,
}

impl Judge for First<'_> {
    fn command(&self, command: &Simple<'_>) -> bool {
        let refused = self.denied.command(Ran {
            program: command.program,
            word: command.word,
            value: command.value,
            words: command.words,
            reads: command.around.reads,
            given: command.around.given,
            writes: command.around.writes,
            behind: command.around.behind,
            kept: command.around.kept,
            place: command.around.place,
        });
        let found = refused.is_some();
        if found {
            *self.refused.borrow_mut() = refused;
        }
        found
    }

    fn is_open_to(&self, _: &str) -> bool {
        false
    }

    fn text(&self, _: &str) -> bool {
        false
    }

    fn prints(&self, program: &str) -> bool {
        prints_its_words(program)
    }
}

/// Whether the words `told` follow one another in `given`, with nothing between two of them but options and
/// the word behind each option, which can be its value: `kubectl -n shop get -o yaml secret` runs
/// `kubectl get secret`, and `kubectl get pods secret` does not.
fn follow(told: &[String], given: &[&str]) -> bool {
    // `reached[n]` says that the words up to here end in the first `n` of `told`.
    let mut reached = vec![false; told.len() + 1];
    let mut behind_an_option = false;
    for word in given {
        let is_option = word.starts_with('-');
        let passes = is_option || behind_an_option;
        for at in (0..told.len()).rev() {
            let stood = at == 0 || reached[at];
            if stood && told[at].eq_ignore_ascii_case(word) {
                reached[at + 1] = true;
            } else if !passes {
                reached[at + 1] = false;
            }
        }
        if reached[told.len()] {
            return true;
        }
        behind_an_option = is_option;
    }
    false
}

/// Whether a command of [`COMMANDS`], given these words, prints the environment or a secret of it.
fn prints(program: &str, words: &[&str]) -> bool {
    match program {
        "env" => {
            let mut words = words.iter();
            while let Some(word) = words.next() {
                match *word {
                    // It begins with none, or says what it is.
                    "-" | "-i" | "--ignore-environment" | "--help" | "--version" => return false,
                    "-u" | "--unset" | "-C" | "--chdir" => {
                        words.next();
                    }
                    word if word.starts_with('-') || word.contains('=') => {}
                    _ => return false,
                }
            }
            true
        }
        "printenv" => {
            let mut names = words
                .iter()
                .filter(|word| !word.starts_with('-'))
                .peekable();
            !words
                .iter()
                .any(|word| matches!(*word, "--help" | "--version"))
                && (names.peek().is_none() || names.any(|name| is_of_a_secret(name)))
        }
        "set" => words.is_empty(),
        _ => words
            .iter()
            .all(|word| matches!(*word, "-p" | "-x" | "-px" | "-xp")),
    }
}

/// Whether a file that a path of [`PATHS`] names holds no secret, by its own name: an example of a `.env`, or
/// a certificate.
fn holds_no_secret(path: &Written) -> bool {
    let last = path.last();
    let is_an_example = EXAMPLES.iter().any(|end| last.ends_with(end));
    let is_a_certificate = last.strip_suffix(".pem").is_some_and(|name| {
        CERTIFICATES.contains(&name) || name.contains("public") || name.ends_with(".pub")
    });
    is_an_example || is_a_certificate
}

/// Whether `input` is that of a search which says where something was found, or how often, and shows no file. That
/// is what a search does that is not told otherwise.
fn is_a_search_for_names(input: &Value) -> bool {
    let mode = input.get("output_mode").and_then(Value::as_str);
    input.get("pattern").is_some() && mode.is_none_or(|mode| mode != "content")
}

/// The signs for files in `text`, which can hold several: `*.ts,.env` and `*.ts .env`, and not `*.{ts,env}`.
fn globs(text: &str) -> impl Iterator<Item = &str> {
    let has_braces = text.contains('{');
    text.split(move |sign: char| sign.is_whitespace() || sign == ',' && !has_braces)
        .filter(|glob| !glob.is_empty())
}

/// Whether `word` says which files are left out, as `!*.pem` and the `:!.env` and `:(exclude).env` of `git`.
fn leaves_out(word: &str) -> bool {
    ["!", ":!", ":^", ":(exclude"]
        .iter()
        .any(|sign| word.starts_with(sign))
}

/// Whether the name of a tool of a connector says that it reads a file: `read` is a word of it, as in `read_file`,
/// `readFile` and `bulkRead`, and not in `update_spreadsheet` and `create_thread`, or it gets one, as
/// `get_file_contents` does. One that marks something as read reads none.
fn says_that_it_reads(tool: &str) -> bool {
    let small = tool.to_ascii_lowercase();
    let is_small = |sign: char| sign.is_ascii_lowercase();
    let is_letter = |sign: char| sign.is_ascii_alphabetic();
    let mut words = small.match_indices("read").filter(|(at, word)| {
        let (before, behind) = (&tool[..*at], &tool[at + word.len()..]);
        let begins = !before.ends_with(is_letter)
            || before.ends_with(is_small) && !tool[*at..].starts_with(is_small);
        let ends = !behind.starts_with(is_small) || behind.starts_with("s_");
        let as_read = ["_as_", "-as-", "As"]
            .iter()
            .any(|word| before.ends_with(word));
        begins && ends && !as_read
    });
    words.next().is_some() || small.contains("get_file") || small.contains("getfile")
}

/// Whether a member of the input of a tool is a path, by its name.
fn is_of_a_path(name: &str) -> bool {
    let name = name.to_lowercase();
    ["path", "file", "uri", "glob"]
        .iter()
        .any(|part| name.contains(part))
}
