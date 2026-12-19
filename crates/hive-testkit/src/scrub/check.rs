//! The check over every fixture: no file that a test reads holds a real name, path or value.
//!
//! # Which files
//!
//! The walk starts at the root of the checkout. A fixture folder is one named `fixtures`, `golden`,
//! `logs`, `scenarios`, `examples`, `snapshots`, `tests` or `testdata` ([`FOLDERS`]), in any case,
//! and one that holds the file `scrubbed.json`, which the scrubber writes. Every file of a fixture
//! folder is a fixture, at any depth and in a folder of any name, but a source file of Rust: a
//! module may share the name of a fixture folder, as `src/golden/` does. Outside a fixture folder
//! the walk leaves out what a build or a package manager writes (`target`, `node_modules`), a
//! folder whose name starts with `.`, and the pages of the docs at the root (`docs`), which no
//! test reads. The walk follows no symbolic link, and each that it meets is a finding: what it
//! points to is no file of the checkout that the check could hold. The files of a fixture folder
//! that holds `scrubbed.json` are held to the strict rules.
//!
//! # The rules, none of which needs a real name
//!
//! | Rule | Holds for | A file fails where |
//! |---|---|---|
//! | link | every file | it is a symbolic link |
//! | unread | every file | it is not text of UTF-8, or it holds a NUL byte, as a file of UTF-16, a packed file or an image does: the other rules cannot read it |
//! | home | every file | it holds a home folder, on any of the three systems, whose owner is not the invented one: under `home`, `homes` or `users` in any case, each also as a share of a network with `$` (`\\fs\home$\someone`), or under `Documents and Settings`; with either separator, as JSON escapes them and in the spellings `\u002f`, `\u005c`, `%2F` and `%5C`; after a separator, or with none before it where a separator follows that is no escape of JSON, as a listing of a packed file writes `home/someone/x`; with an owner that starts with any letter or digit; after a climb by `..`, as `/home/dev/../someone` reaches; and after a `~` before a separator (`~someone/`). The folders that Windows and macOS share (`Shared`, `Public`, `Default`, `All Users`) are no owner |
//! | planted | every file but a scenario that plants on purpose, one under the folder `scenarios` of a crate (`crates/<crate>/scenarios/`) that holds no `scrubbed.json` | it holds a planted value, in any case, in hex or in base64 |
//! | address | every file | it holds an address of mail or of the web outside the names kept for examples (`.test`, `.example`, `.invalid`, `localhost`, and `example.com`, `.net` and `.org`), or an address of the internet outside the ranges kept for documents and the loopback. An address of the web is held by the name that it reaches. An address of the internet is found anywhere: of version 4 any other, and of version 6 one of a range that is handed out, global (`2000::/3`), local (`fc00::/7`, `fe80::/9`) or carrying one of version 4 (`::ffff:0:0/96`, `64:ff9b::/96`), outside `2001:db8::/32` and `3fff::/20`. The rest of the space of version 6 is handed out to no one, and a drawn text such as `b::` falls there. A name of a host is found alone too: one that ends in `.com`, `.net` or `.org`, or in an ending that a network keeps for itself (`.local`, `.lan`, `.corp`, `.internal` and the like), written in small letters; one with no dot after an account and `@` (`someone@buildbox`), but a version of a package (`@latest`); and one at the head of a path of a Windows network (`\\fileserver\share`). So is the address of a network card, outside the range kept for documents |
//! | key | every file | it holds a text with the form of a key of a known provider, of a token of the web (JWT), the head of a private key, a token of any form after `Bearer`, or a secret key of AWS: after its name, or alone as forty characters of base64 with the look of one drawn at random |
//! | words | a scrubbed fixture | a value has not the form that the scrubber writes under the class that the fixture's rules give it: a text of a word outside the kit's list that is no phrase that its rule names, a name outside its list of the sort, a kept text that is no word of a harness, an id with a letter after `f`, a path, a tool or a model with a part that is no invented word where the scrubber writes one, a time of no form of a time, a secret other than `<secret>`, or a number other than `0` where the scrubber writes `0`. A key that no rule names and that is no invented word fails it, a line that is no JSON fails it too, and so does every file of a fixture whose `scrubbed.json` does not read or is of another form |
//! | own | every file, on a machine that has them | it holds a name that the machine gives of itself, of its user, its home folder or its host, or a name of the file that the person keeps outside the repository (`HIVE_OWN_NAMES`) ([`own_names`]). A stock name of an account of an image or a runner, as `node` or `runner`, and the name of the project are none of the person's, and are not looked for |
//!
//! The rule `own` finds nothing on a runner of CI, which has no name of the person's: there the
//! other rules hold the fixtures, and the rule `words` holds every value of a scrubbed one to the
//! form that the scrubber writes for its class. What a value held before the scrub cannot be read
//! from it, so a kept word of a harness, an id, a time and a number that the scrubber keeps or
//! counts are held to their form alone.
//! A finding names the file, the line and the rule, and never the text that it found.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;

use crate::runner::process::until;

use super::{
    Class, Compiled, FILES, Json, Place, SCRUBBED, SCRUBBED_FORM, SECRET, ending_of, findable,
    holds_name, is_drive, is_ending, is_home, is_name_of_a_model, is_phrase_of_a_harness,
    is_word_of_a_harness, planted, words,
};

/// The names of the fixture folders, compared without case.
pub const FOLDERS: &[&str] = &[
    "fixtures",
    "golden",
    "logs",
    "scenarios",
    "examples",
    "snapshots",
    "tests",
    "testdata",
];

/// The folders that the walk leaves out where they are no fixture folder: what a build and a
/// package manager write.
const LEFT_OUT: &[&str] = &["target", "node_modules"];

/// The folder of the pages of the docs, at the root of the checkout, which the walk leaves out.
const DOCS: &str = "docs";

/// The variable that names the file of the person's own names, one on each line, outside the
/// repository. A line that starts with `#` is a comment.
pub const OWN_NAMES_VAR: &str = "HIVE_OWN_NAMES";

/// One finding: the file, the line, and the rule that it breaks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Finding {
    /// The file, from the root of the checkout where [`check_all`] found it.
    pub file: PathBuf,
    /// The line, from 1, or 0 where the finding is of the whole file.
    pub line: u64,
    /// The rule.
    pub rule: &'static str,
}

/// The owners of a home folder that are no person: the invented one, and the folders that Windows
/// and macOS share, `All Users` by its first word.
const NO_OWNER: &[&str] = &["dev", "shared", "public", "default", "all"];

/// The names kept for examples.
const EXAMPLE_NAMES: &[&str] = &["localhost", "example.com", "example.net", "example.org"];

/// The endings of the names kept for examples.
const EXAMPLE_ENDINGS: &[&str] = &[
    ".test",
    ".example",
    ".invalid",
    ".localhost",
    ".example.com",
    ".example.net",
    ".example.org",
];

/// Every fixture below the root of a checkout, and every symbolic link that the walk meets, in the
/// order of their paths.
pub fn fixtures(root: &Path) -> io::Result<Vec<PathBuf>> {
    fn walk(
        folder: &Path,
        inside: bool,
        top: bool,
        found: &mut BTreeSet<PathBuf>,
    ) -> io::Result<()> {
        let inside = inside || folder.join(SCRUBBED).is_file();
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if kind.is_symlink() {
                found.insert(path);
            } else if kind.is_dir() {
                if inside {
                    walk(&path, true, false, found)?;
                } else if !LEFT_OUT.contains(&name.as_ref())
                    && !name.starts_with('.')
                    && !(top && name == DOCS)
                {
                    let fixtures = FOLDERS.iter().any(|one| one.eq_ignore_ascii_case(&name));
                    walk(&path, fixtures, false, found)?;
                }
            } else if kind.is_file()
                && inside
                && path.extension().is_none_or(|ending| ending != "rs")
            {
                found.insert(path);
            }
        }
        Ok(())
    }
    let mut found = BTreeSet::new();
    walk(root, false, true, &mut found)?;
    Ok(found.into_iter().collect())
}

/// Whether a file is a scenario that plants on purpose: one below the folder `scenarios` of a
/// crate, read from the path of the file below the root of its checkout, where no folder from
/// `scenarios` down to the file holds `scrubbed.json`.
fn plants_on_purpose(file: &Path, root: Option<&Path>) -> bool {
    let parts: Vec<_> = file.components().collect();
    let scenario = parts.len() > 3
        && parts[0].as_os_str() == "crates"
        && matches!(parts[1], Component::Normal(_))
        && parts[2].as_os_str() == "scenarios";
    scenario
        && root.is_none_or(|root| {
            let mut folder = root.join(file);
            let scenarios = root.join(parts[..3].iter().collect::<PathBuf>());
            while folder.pop() && folder.starts_with(&scenarios) {
                if folder.join(SCRUBBED).exists() {
                    return false;
                }
            }
            true
        })
}

/// Holds the bytes of one fixture to the rules, with the person's own names in `own`. `file` is
/// the path of the fixture below the root of its checkout, as a finding names it, and `root` the
/// root of that checkout, where the rule `words` reads the `scrubbed.json` beside the file. A
/// text that is no file of a checkout, as a golden log that a test holds in memory, has no root:
/// nothing is read for it, and the rule `words` does not hold it.
pub fn check(file: &Path, bytes: &[u8], root: Option<&Path>, own: &[String]) -> Vec<Finding> {
    let unread = std::str::from_utf8(bytes).is_err() || bytes.contains(&0);
    let text = String::from_utf8_lossy(bytes);
    let own: Vec<&String> = own.iter().filter(|name| findable(name)).collect();
    let planting = plants_on_purpose(file, root);
    let outside = root.map_or_else(BTreeSet::new, |root| words_outside(&root.join(file), &text));
    let finding = |line: u64, rule: &'static str| Finding {
        file: file.to_path_buf(),
        line,
        rule,
    };
    let mut findings = Vec::new();
    if unread {
        findings.push(finding(0, "unread"));
    }
    if outside.contains(&0) {
        findings.push(finding(0, "words"));
    }
    for (line, text) in (1_u64..).zip(text.split('\n')) {
        let broken = [
            ("home", holds_home(text)),
            ("planted", !planting && planted::holds(text)),
            ("address", holds_address(text)),
            ("key", holds_key(text)),
            ("words", outside.contains(&line)),
            ("own", own.iter().any(|name| holds_name(text, name))),
        ];
        findings.extend(
            broken
                .into_iter()
                .filter(|(_, broken)| *broken)
                .map(|(rule, _)| finding(line, rule)),
        );
    }
    findings
}

/// Holds every fixture of the checkout at `root` to the rules, with the names of [`own_names`].
/// Each finding names its file from the root of the checkout.
pub fn check_all(root: &Path) -> io::Result<Vec<Finding>> {
    let root = fs::canonicalize(root)?;
    let own = own_names(&root)?;
    check_all_with(&root, &own)
}

/// [`check_all`] at a root that is canonical, with the names `own`.
fn check_all_with(root: &Path, own: &[String]) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for path in fixtures(root)? {
        let file = path.strip_prefix(root).unwrap_or(&path);
        if fs::symlink_metadata(&path)?.file_type().is_symlink() {
            findings.push(Finding {
                file: file.to_path_buf(),
                line: 0,
                rule: "link",
            });
            continue;
        }
        findings.extend(check(file, &fs::read(&path)?, Some(root), own));
    }
    Ok(findings)
}

/// The names that the machine gives of itself, and those of the file that [`OWN_NAMES_VAR`] names
/// outside the repository, each once. The machine's are the names of its user and of its home
/// folder, and the name of its host as the system gives it, whole and its first label: in the
/// variables `COMPUTERNAME` and `HOSTNAME`, in the files of Linux, and where those say none, as
/// on Windows and macOS, as the program `hostname` prints it, which fails the names where it does
/// not end within ten seconds. A runner of CI, where `CI` is set,
/// has no name of the person's, so its names are not looked for. A name of fewer than three
/// characters, one that the kit invents, and one that a machine gives without a person
/// ([`NO_PERSON`](super::NO_PERSON)) are not looked for either.
pub fn own_names(repository: &Path) -> io::Result<Vec<String>> {
    own_names_of(
        |name| std::env::var(name).ok(),
        host_names,
        Some(repository),
    )
}

/// The names of [`own_names`] for a scrub that writes the fixture `fixture`, in an environment
/// whose variables `var` gives, as [`Scrubber::folder`](super::Scrubber::folder) looks for them.
/// The file of names is refused inside the checkout that will hold the fixture: the nearest
/// folder above it that holds `.git`.
pub(super) fn own_names_for(
    fixture: &Path,
    var: impl Fn(&str) -> Option<String>,
) -> io::Result<Vec<String>> {
    own_names_of(var, host_names, checkout_of(fixture)?.as_deref())
}

/// The checkout that holds a path, the nearest folder above it that holds `.git`, a folder of
/// a clone or a file of a worktree; none for a path outside every checkout.
fn checkout_of(path: &Path) -> io::Result<Option<PathBuf>> {
    Ok(std::path::absolute(path)?
        .ancestors()
        .skip(1)
        .find(|folder| folder.join(".git").exists())
        .map(Path::to_path_buf))
}

/// How long the program `hostname` has to print the name of the host, which it does at once.
const HOSTNAME_WAIT: Duration = Duration::from_secs(10);

/// The names that the system gives its host, as it says them: the files of the kernel of Linux
/// and of its system, and where they say none, as on Windows and macOS, what the program
/// `hostname` prints ([`printed_host_name`]). A system where neither says one gives none.
fn host_names() -> io::Result<Vec<String>> {
    let said = |text: String| Some(text.trim().to_owned()).filter(|name| !name.is_empty());
    let mut names: Vec<String> = ["/proc/sys/kernel/hostname", "/etc/hostname"]
        .into_iter()
        .filter_map(|file| fs::read_to_string(file).ok().and_then(said))
        .collect();
    if names.is_empty() {
        names.extend(printed_host_name(Command::new("hostname"), HOSTNAME_WAIT)?.and_then(said));
    }
    Ok(names)
}

/// The name of the host as `program` prints it, read after its end: it prints one line, which the
/// pipe holds until then. None where the system has no such program or it fails, and an error
/// where it does not end within `wait`, since the name that the output must not hold is then not
/// known; the program is ended then. The wait is the kit's one bounded wait ([`until`]).
fn printed_host_name(mut program: Command, wait: Duration) -> io::Result<Option<String>> {
    let name = program.get_program().to_string_lossy().into_owned();
    let Ok(mut running) = program
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Ok(None);
    };
    let ended = until(wait, Duration::from_millis(5), || {
        running.try_wait().transpose()
    });
    if !matches!(ended, Some(Ok(_))) {
        let _ = running.kill();
        let _ = running.wait();
    }
    let status = match ended {
        Some(Ok(status)) => status,
        Some(Err(error)) => {
            return Err(io::Error::new(
                error.kind(),
                format!(
                    "the program {name} did not say whether it ended, so the name of the host is not known: {error}"
                ),
            ));
        }
        None => {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the program {name} did not end within {wait:?}, so the name of the host is not known"
                ),
            ));
        }
    };
    let mut printed = Vec::new();
    let read = running
        .stdout
        .take()
        .is_some_and(|mut output| output.read_to_end(&mut printed).is_ok());
    Ok((status.success() && read).then(|| String::from_utf8_lossy(&printed).into_owned()))
}

/// [`own_names`] from the variables of an environment, the names that the system gives its host,
/// asked only where they are looked for, and the checkout inside which the file of names is
/// refused.
fn own_names_of(
    var: impl Fn(&str) -> Option<String>,
    hosts: impl FnOnce() -> io::Result<Vec<String>>,
    repository: Option<&Path>,
) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    if var("CI").is_none() {
        for name in ["USER", "USERNAME", "LOGNAME"] {
            names.extend(var(name));
        }
        for home in ["HOME", "USERPROFILE"] {
            names.extend(var(home).and_then(|home| {
                home.split(['/', '\\'])
                    .rfind(|part| !part.is_empty())
                    .map(str::to_owned)
            }));
        }
        let mut machine: Vec<String> = ["COMPUTERNAME", "HOSTNAME"]
            .into_iter()
            .filter_map(&var)
            .collect();
        machine.extend(hosts()?);
        for host in &machine {
            let host = host.trim().trim_end_matches('.');
            names.push(host.to_owned());
            names.extend(host.split('.').next().map(str::to_owned));
        }
    }
    if let Some(file) = var(OWN_NAMES_VAR).filter(|file| !file.trim().is_empty()) {
        let unread = |error: io::Error| {
            io::Error::new(
                error.kind(),
                format!("{OWN_NAMES_VAR} names a file of names that does not read: {error}"),
            )
        };
        let file = fs::canonicalize(file.trim()).map_err(unread)?;
        let repository = repository.map(fs::canonicalize).transpose()?;
        if repository.is_some_and(|repository| file.starts_with(repository)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{OWN_NAMES_VAR} names a file inside the repository, where it would be committed: keep the names outside it"
                ),
            ));
        }
        names.extend(
            fs::read_to_string(&file)
                .map_err(unread)?
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .map(str::to_owned),
        );
    }
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if findable(name) && !kept.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
            kept.push(name.to_owned());
        }
    }
    Ok(kept)
}

/// A regular expression of the check, made once.
fn form(made: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    made.get_or_init(|| Regex::new(pattern).expect("a form of the check is a regular expression"))
}

/// The spellings of a separator of a path that JSON and an address of the web give it, compared
/// without case, beside `/` and `\` as they are.
const ESCAPED_SEPARATORS: &[&str] = &[r"\u002f", r"\u005c", "%2f", "%5c"];

/// A folder of homes, on any system and in any case: `home`, `homes` and `users`, each also as a
/// share of a network with `$`, and `Documents and Settings`, after a separator in any of its
/// spellings, the start of the line, or a character that joins no name. What follows it is read
/// by [`owners_after`].
fn home_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r"(?i)(^|[^\p{L}\p{N}._$%-]|\\u00(?:2f|5c)|%(?:2f|5c))(?:homes?\$?|users\$?|documents and settings)",
    )
}

/// The home of a person named after a `~`, before a separator.
fn tilde_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r#"(?:^|[\s"'=(,])~([\p{L}\p{N}][\p{L}\p{N}._-]*)[/\\]"#,
    )
}

/// The length of the separators of a path at the start of a text, in any of their spellings, one
/// or more in a row, as JSON doubles a backslash. 0 where the text starts with none.
fn separators_at(text: &str) -> usize {
    let mut length = 0;
    loop {
        let rest = &text[length..];
        let one = ESCAPED_SEPARATORS
            .iter()
            .find(|spelt| {
                rest.get(..spelt.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(spelt))
            })
            .map_or_else(
                || usize::from(rest.starts_with(['/', '\\'])),
                |spelt| spelt.len(),
            );
        if one == 0 {
            return length;
        }
        length += one;
    }
}

/// The owners that a path names after a folder of homes: the part right below it, and each part
/// that comes there after a climb by `..`, as `/home/dev/../someone` names `someone`. `depth` is
/// how far below the folder of homes the path starts. An owner starts with a letter or a digit.
fn owners_after(path: &str, mut depth: usize) -> Vec<&str> {
    let mut owners = Vec::new();
    let mut at = 0;
    loop {
        let separators = separators_at(&path[at..]);
        if separators == 0 {
            return owners;
        }
        at += separators;
        let rest = &path[at..];
        let length = rest
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '$' | '~')))
            .unwrap_or(rest.len());
        let part = &rest[..length];
        at += length;
        match part {
            "" => return owners,
            "." => {}
            ".." if depth == 0 => return owners,
            ".." => depth -= 1,
            _ => {
                if depth == 0 && part.starts_with(char::is_alphanumeric) {
                    owners.push(part);
                }
                depth += 1;
            }
        }
    }
}

/// Whether a line holds a home folder of an owner who is not the invented one: after a folder of
/// homes in any of its forms, with a separator in any of its spellings, or after a `~`. A folder
/// of homes with no separator before it, as a listing of a packed file writes `home/someone`, is
/// one where a separator follows it that is no escape of JSON ([`starts_with_escape`]), as a
/// text writes `home\n` at the end of a line. So a single backslash before `b`, `f`, `n`, `r`,
/// `t` or `u` there is read as an escape, and an owner who starts with one of them is not found
/// after a folder of homes with nothing before it. The `Users` of `All Users`, the folder that
/// every user of Windows shares, is no folder of homes.
fn holds_home(line: &str) -> bool {
    let other = |owner: &str| !NO_OWNER.iter().any(|no| owner.eq_ignore_ascii_case(no));
    let after_folder = home_form().captures_iter(line).any(|parts| {
        let (Some(lead), Some(found)) = (parts.get(1), parts.get(0)) else {
            return false;
        };
        let before = &line[..lead.end()];
        let shared = found.as_str()[lead.as_str().len()..].eq_ignore_ascii_case("users")
            && before
                .len()
                .checked_sub(4)
                .and_then(|start| before.get(start..))
                .is_some_and(|last| last.eq_ignore_ascii_case("all "));
        if shared {
            return false;
        }
        let rest = &line[found.end()..];
        let led = separators_at(lead.as_str()) > 0;
        let slashed = separators_at(rest) > 0 && !starts_with_escape(rest);
        (led || slashed) && owners_after(rest, 0).into_iter().any(other)
    });
    let after_tilde = tilde_form().captures_iter(line).any(|parts| {
        parts.get(1).is_some_and(|owner| {
            other(owner.as_str()) || owners_after(&line[owner.end()..], 1).into_iter().any(other)
        })
    });
    after_folder || after_tilde
}

/// Whether a text starts with an escape of JSON that is no separator, as `home` ends a line
/// before `\n`: a backslash before `"`, `b`, `f`, `n`, `r`, `t` or `u`, but the escapes of the
/// separators themselves.
fn starts_with_escape(text: &str) -> bool {
    let separator = ESCAPED_SEPARATORS.iter().any(|spelt| {
        text.get(..spelt.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(spelt))
    });
    !separator
        && text
            .strip_prefix('\\')
            .and_then(|after| after.chars().next())
            .is_some_and(|next| matches!(next, '"' | 'b' | 'f' | 'n' | 'r' | 't' | 'u'))
}

/// An address of mail, and the name after its `@`.
fn mail_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r"[A-Za-z0-9._%+-]+@([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,63})",
    )
}

/// An address of the web, and the name or the address of the internet that it reaches.
fn web_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r#"[A-Za-z][A-Za-z0-9+.-]*://(?:[^@/ \t\r\n"'<>]*@)?(\[[0-9A-Fa-f:.]+\]|[A-Za-z0-9.-]+)"#,
    )
}

/// A name of a host alone, by the ending of a name that is handed out or that a network keeps for
/// itself, written in small letters: a name of a program or of a language such as `ASP.NET` is
/// written otherwise.
fn host_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r"[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.(?:com|net|org|localdomain|local|lan|corp|internal|intranet|intra|private|arpa)",
    )
}

/// An account at a host whose name has no dot, as `ssh` and `scp` write it, and the name.
fn account_at_host_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r"(?:^|[^A-Za-z0-9._%+@-])[A-Za-z0-9._%+-]+@([a-z][a-z0-9-]+)",
    )
}

/// The words after `@` that name a version of a package of npm and no host.
const NO_HOST: &[&str] = &["latest", "next", "beta", "alpha", "canary", "rc", "stable"];

/// A host of a path of a Windows network, as it is (`\\host\share`) and as JSON writes it, with
/// the backslashes in front, the name, and the backslashes after it.
fn network_path_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        r#"(?:^|[\s"'=(,])(\\{4}|\\{2})([A-Za-z][A-Za-z0-9.-]+)(\\+)(?:[^\\"]|$)"#,
    )
}

/// An address of a network card: six pairs of hex digits.
fn card_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(&MADE, r"[0-9A-Fa-f]{2}(?:[:-][0-9A-Fa-f]{2}){5}")
}

/// Whether an address of a network card names a card: none but the address of no card, the one
/// to every card, and the range kept for documents (`00-00-5E-00-53-00` to `00-00-5E-00-53-FF`).
fn names_card(address: &str) -> bool {
    let digits: String = address
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_ascii_lowercase();
    !(digits == "000000000000" || digits == "ffffffffffff" || digits.starts_with("00005e0053"))
}

/// What may be an address of the internet of version 4.
fn ipv4_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(&MADE, r"[0-9]{1,3}(?:\.[0-9]{1,3}){3}")
}

/// What may be an address of the internet of version 6.
fn ipv6_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(&MADE, r"[0-9A-Fa-f]{0,4}(?::[0-9A-Fa-f]{0,4}){2,7}")
}

/// Whether a line holds an address outside the names and the ranges kept for examples.
fn holds_address(line: &str) -> bool {
    let named = |host: &str| {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        EXAMPLE_NAMES.contains(&host.as_str())
            || EXAMPLE_ENDINGS.iter().any(|ending| host.ends_with(ending))
    };
    let mail = mail_form()
        .captures_iter(line)
        .any(|parts| parts.get(1).is_some_and(|host| !named(host.as_str())));
    let web = web_form().captures_iter(line).any(|parts| {
        parts.get(1).is_some_and(|host| {
            let host = host.as_str();
            // An address of the internet in its place is held by its own rule below.
            !host.starts_with('[') && host.parse::<Ipv4Addr>().is_err() && !named(host)
        })
    });
    let v4 = ipv4_form()
        .find_iter(line)
        .filter(|found| apart(line, found.start(), found.end(), &['.']))
        .filter_map(|found| found.as_str().parse::<Ipv4Addr>().ok())
        .any(names_v4);
    let v6 = ipv6_form()
        .find_iter(line)
        .filter(|found| apart(line, found.start(), found.end(), &['.', ':']))
        .filter_map(|found| found.as_str().parse::<Ipv6Addr>().ok())
        .any(names_v6);
    let host = host_form().find_iter(line).any(|found| {
        // A name stands apart where no part of a longer name or word is joined to it.
        let before = line[..found.start()].chars().next_back();
        let mut after = line[found.end()..].chars();
        !before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            && !match after.next() {
                Some(c) if c.is_ascii_alphanumeric() || c == '-' || c == '_' => true,
                Some('.') => after.next().is_some_and(|c| c.is_ascii_alphanumeric()),
                _ => false,
            }
            && !named(found.as_str())
    });
    let account = account_at_host_form().captures_iter(line).any(|parts| {
        parts.get(1).is_some_and(|host| {
            !line[host.end()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@'))
                && !NO_HOST.contains(&host.as_str())
                && !named(host.as_str())
        })
    });
    let network = network_path_form().captures_iter(line).any(|parts| {
        match (parts.get(1), parts.get(2), parts.get(3)) {
            (Some(before), Some(host), Some(after)) => {
                before.len() == 2 * after.len() && !named(host.as_str())
            }
            _ => false,
        }
    });
    let card = card_form()
        .find_iter(line)
        .filter(|found| apart(line, found.start(), found.end(), &[':', '-']))
        .any(|found| names_card(found.as_str()));
    mail || web || v4 || v6 || host || account || network || card
}

/// Whether an address of version 4 lies outside the loopback, the unspecified address and the
/// ranges kept for documents.
fn names_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(address.is_loopback()
        || address.is_unspecified()
        || matches!((a, b, c), (192, 0, 2) | (198, 51, 100) | (203, 0, 113)))
}

/// Whether an address of version 6 lies in a range that is handed out, outside the ranges kept for
/// documents: a global one, a local one, or one that carries an address of version 4 that
/// [`names_v4`] finds. The rest of the space is handed out to no one, and a drawn text such as
/// `b::` falls there.
fn names_v6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    let [first, second, ..] = segments;
    let [.., a, b, c, d] = address.octets();
    if address.to_ipv4_mapped().is_some() || segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return names_v4(Ipv4Addr::new(a, b, c, d));
    }
    let global = first & 0xe000 == 0x2000;
    let local = first & 0xfe00 == 0xfc00 || first & 0xff80 == 0xfe80;
    let documents = (first, second) == (0x2001, 0x0db8) || (first == 0x3fff && second < 0x1000);
    (global || local) && !documents
}

/// Whether a match stands apart in its line: no letter, digit or one of `joined` right before it
/// or right after it.
fn apart(line: &str, start: usize, end: usize, joined: &[char]) -> bool {
    let joins = |c: char| c.is_ascii_alphanumeric() || joined.contains(&c);
    !line[..start].chars().next_back().is_some_and(joins)
        && !line[end..].chars().next().is_some_and(joins)
}

/// The keys of the known providers, after a character that does not join them to a word, and the
/// head of a private key.
fn key_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        concat!(
            r"(?:^|[^A-Za-z0-9_-])(",
            r"sk-ant-[A-Za-z0-9_-]{20,}",
            r"|sk-proj-[A-Za-z0-9_-]{20,}",
            r"|sk-[A-Za-z0-9]{20,}",
            r"|gh[pousr]_[A-Za-z0-9]{36,}",
            r"|github_pat_[A-Za-z0-9_]{22,}",
            r"|A[KS]IA[0-9A-Z]{16}",
            r"|AIza[0-9A-Za-z_-]{35}",
            r"|xox[abposr]-[A-Za-z0-9-]{10,}",
            r"|[rs]k_live_[0-9A-Za-z]{24,}",
            r"|glpat-[A-Za-z0-9_-]{20,}",
            r"|npm_[A-Za-z0-9]{36}",
            r"|eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
            r")|-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----",
        ),
    )
}

/// A token after `Bearer`, as a header of the web carries one of any form, and a secret key of
/// AWS after its name.
fn named_key_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(
        &MADE,
        concat!(
            r"(?i)(?:^|[^A-Za-z0-9])bearer\s+[A-Za-z0-9._~+/-]{16,}",
            r#"|(?:aws_?)?secret_?access_?key["']?\s*[:=]?\s*["']?[A-Za-z0-9/+]{40}"#,
        ),
    )
}

/// What may be a secret key of AWS on its own: forty characters of base64.
fn aws_secret_form() -> &'static Regex {
    static MADE: OnceLock<Regex> = OnceLock::new();
    form(&MADE, r"[A-Za-z0-9/+]{40}")
}

/// Whether forty characters of base64 have the look of a secret key of AWS, which is drawn at
/// random: at least four capitals, four small letters and two digits, and no more than two `/`
/// with none at either end, as a path of forty characters has.
fn looks_drawn(key: &str) -> bool {
    let count = |test: fn(&u8) -> bool| key.bytes().filter(test).count();
    count(u8::is_ascii_uppercase) >= 4
        && count(u8::is_ascii_lowercase) >= 4
        && count(u8::is_ascii_digit) >= 2
        && key.bytes().filter(|byte| *byte == b'/').count() <= 2
        && !key.starts_with('/')
        && !key.ends_with('/')
}

/// Whether a line holds a text with the form of a key. A key of the plain form `sk-` mixes
/// capitals, small letters and digits, as a drawn word does not.
fn holds_key(line: &str) -> bool {
    let known =
        key_form()
            .captures_iter(line)
            .any(|parts| match parts.get(1).map(|key| key.as_str()) {
                None => true,
                Some(key) if key.starts_with("sk-ant-") || key.starts_with("sk-proj-") => true,
                Some(key) => match key.strip_prefix("sk-") {
                    Some(body) => {
                        body.bytes().any(|byte| byte.is_ascii_uppercase())
                            && body.bytes().any(|byte| byte.is_ascii_lowercase())
                            && body.bytes().any(|byte| byte.is_ascii_digit())
                    }
                    None => true,
                },
            });
    let aws = aws_secret_form().find_iter(line).any(|found| {
        apart(
            line,
            found.start(),
            found.end(),
            &['/', '+', '=', '_', '-', '.'],
        ) && looks_drawn(found.as_str())
    });
    known || aws || named_key_form().is_match(line)
}

/// The lines of a file of a scrubbed fixture that hold a value or a key of no form that the
/// scrubber writes, or that are no JSON, with 0 where the fixture's `scrubbed.json` does not read.
/// Empty for a file of no scrubbed fixture.
fn words_outside(file: &Path, text: &str) -> BTreeSet<u64> {
    let mut lines = BTreeSet::new();
    let name = file.file_name().and_then(|name| name.to_str());
    let Some(folder) = file.parent().filter(|_| name != Some(SCRUBBED)) else {
        return lines;
    };
    let rules = match fs::read_to_string(folder.join(SCRUBBED)) {
        Ok(scrubbed) => rules_of(&scrubbed),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return lines,
        Err(_) => None,
    };
    let Some((harness, recording)) = rules else {
        lines.insert(0);
        return lines;
    };
    if name == Some(FILES[0]) {
        match serde_json::from_str::<Json>(text) {
            Ok(value) => {
                for outside in texts_outside(&value, &recording) {
                    let line = (1_u64..)
                        .zip(text.split('\n'))
                        .find(|(_, line)| line.contains(&outside))
                        .map_or(1, |(number, _)| number);
                    lines.insert(line);
                }
            }
            Err(_) => {
                lines.insert(0);
            }
        }
    } else {
        for (number, line) in (1_u64..).zip(text.split('\n')) {
            if line.trim().is_empty() {
                continue;
            }
            let fits = serde_json::from_str::<Json>(line)
                .is_ok_and(|value| texts_outside(&value, &harness).is_empty());
            if !fits {
                lines.insert(number);
            }
        }
    }
    lines
}

/// The rules of the harness and of `recording.json` that a `scrubbed.json` of the form of this
/// scrubber names. A rule is its path and the word of its class, and a rule of the class `text`
/// may name, as a third item, the phrases that it keeps whole, each of the form of a phrase of a
/// harness. A rule of any other form does not read.
fn rules_of(scrubbed: &str) -> Option<(Compiled, Compiled)> {
    let value: serde_json::Value = serde_json::from_str(scrubbed).ok()?;
    if value.get("scrubbed")?.as_u64()? != SCRUBBED_FORM {
        return None;
    }
    let read = |key: &str| -> Option<Compiled> {
        let rules = value
            .get(key)?
            .as_array()?
            .iter()
            .map(|rule| {
                let rule = rule
                    .as_array()
                    .filter(|rule| (2..=3).contains(&rule.len()))?;
                let class = Class::of_spelling(rule[1].as_str()?)?;
                let phrases = match rule.get(2) {
                    None => Vec::new(),
                    Some(phrases) if class == Class::Text => phrases
                        .as_array()?
                        .iter()
                        .map(|phrase| {
                            phrase
                                .as_str()
                                .filter(|phrase| is_phrase_of_a_harness(phrase))
                                .map(str::to_owned)
                        })
                        .collect::<Option<Vec<_>>>()?,
                    Some(_) => return None,
                };
                Some((rule[0].as_str()?, class, phrases))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Compiled::of(rules))
    };
    Some((read("rules")?, read("recording")?))
}

/// The values inside a value that have not the form that the scrubber writes under the class that
/// the rules give them ([`written_under`]), and the keys that no rule names and that are no
/// invented word, each as it is written in JSON, so that its line can be found.
pub(super) fn texts_outside(value: &Json, rules: &Compiled) -> Vec<String> {
    fn walk(value: &Json, path: &mut Vec<Place>, rules: &Compiled, outside: &mut Vec<String>) {
        match value {
            Json::Object(entries) => {
                for (key, inner) in entries {
                    if !key.is_empty() && !rules.names_key(path, key) && !words::is_word(key) {
                        outside.push(quoted(key));
                    }
                    path.push(Place::Key(key.clone()));
                    walk(inner, path, rules, outside);
                    path.pop();
                }
            }
            Json::List(items) => {
                path.push(Place::Item);
                for item in items {
                    walk(item, path, rules, outside);
                }
                path.pop();
            }
            Json::String(text) => {
                if !text.is_empty()
                    && !written_under(rules.class(path), text)
                    && !rules.keeps_whole(path, text)
                {
                    outside.push(quoted(text));
                }
            }
            Json::Number(number) => {
                let fits = match rules.class(path) {
                    Class::Keep | Class::Time => true,
                    Class::Id => number.is_u64() || number.as_f64().is_some_and(|n| n >= 0.0),
                    _ => number.as_f64() == Some(0.0),
                };
                if !fits {
                    outside.push(number.to_string());
                }
            }
            Json::Null | Json::Bool(_) => {}
        }
    }
    fn quoted(text: &str) -> String {
        serde_json::Value::String(text.to_owned()).to_string()
    }
    let mut outside = Vec::new();
    walk(value, &mut Vec::new(), rules, &mut outside);
    outside
}

/// Whether a text that is not empty has a form that the scrubber writes under its class: a word
/// of a harness where it keeps one, an id whose letters are of `a` to `f`, a path of invented
/// words, a name of the kit's list of its sort, a text of the kit's words, a time, or the word of
/// a secret. What a value held before the scrub cannot be read from it, so a scrubbed value is
/// held to its form.
fn written_under(class: Class, text: &str) -> bool {
    let invented_text = || text.split_whitespace().all(words::is_word);
    match class {
        Class::Keep => is_word_of_a_harness(text),
        Class::Id => text.chars().all(|c| {
            if c.is_alphabetic() {
                matches!(c, 'a'..='f' | 'A'..='F')
            } else {
                !c.is_numeric() || c.is_ascii_digit()
            }
        }),
        Class::Path => path_written(text),
        Class::Tool => match text.contains("__") {
            true => text.split("__").enumerate().all(|(index, part)| {
                part.is_empty() || (index == 0 && part == "mcp") || words::is_word(part)
            }),
            false => is_word_of_a_harness(text),
        },
        Class::Model => match text.rsplit_once('/') {
            Some((served, name)) => {
                is_name_of_a_model(name)
                    && served
                        .split('/')
                        .all(|part| part.is_empty() || words::is_word(part))
            }
            None => is_name_of_a_model(text),
        },
        Class::Name(sort) => words::is_name(sort, text),
        Class::Text | Class::Phrases(_) => invented_text(),
        Class::Time => {
            static WRITTEN: OnceLock<Regex> = OnceLock::new();
            let written = form(
                &WRITTEN,
                r"^-?[0-9]+-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?Z$",
            );
            let digits = text.strip_prefix('-').unwrap_or(text);
            (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
                || written.is_match(text)
                || invented_text()
        }
        Class::Secret => text == SECRET,
    }
}

/// Whether a path has the form that the scrubber writes: each part empty, the invented owner after
/// a folder of homes, a part that holds no name (of fewer than two characters, with no letter or
/// digit, a folder of homes, a drive), the invented home `~dev`, or an invented word with its
/// leading dot and, for the file name, a known ending or an invented one.
fn path_written(text: &str) -> bool {
    let parts: Vec<&str> = text.split(['/', '\\']).collect();
    let last = parts.len() - 1;
    let owner = format!("~{}", words::OWNER);
    parts.iter().enumerate().all(|(index, part)| {
        if part.is_empty() {
            return true;
        }
        if index > 0 && is_home(parts[index - 1]) {
            return *part == words::OWNER;
        }
        if part.chars().count() < 2
            || !part.chars().any(char::is_alphanumeric)
            || is_home(part)
            || (index == 0 && (is_drive(part) || *part == owner))
        {
            return true;
        }
        let rest = part.strip_prefix('.').unwrap_or(part);
        match ending_of(rest).filter(|_| index == last) {
            Some((stem, ending)) => {
                words::is_word(stem) && (is_ending(ending) || words::is_word(ending))
            }
            None => words::is_word(rest),
        }
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;
    use crate::fake::dialect::Moment;
    use crate::fake::native::{HARNESS, LINE, Line};
    use crate::fake::script::Step;
    use crate::scrub::{Report, Rules, Scrubber};

    /// A folder of a test's own under the folder of temporary files, gone at its end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("hive-check-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("a scratch folder is made");
            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A file of fixtures of no scrubbed folder, which a test checks in memory.
    fn loose() -> &'static Path {
        Path::new("crates/hive-testkit/fixtures/loose.jsonl")
    }

    /// The lines of a text and the rules that each breaks, for a file that is read where its path
    /// says: a test gives a path from the working folder, or a whole one under its scratch folder.
    fn broken(file: &Path, text: &str, own: &[String]) -> Vec<(u64, &'static str)> {
        check(file, text.as_bytes(), Some(Path::new("")), own)
            .into_iter()
            .map(|finding| (finding.line, finding.rule))
            .collect()
    }

    /// The root of the checkout that holds the kit.
    fn workspace() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("the kit is a crate of the folder crates of the checkout")
    }

    /// Findings as a test prints them: the file, the line and the rule of each.
    fn listed(findings: &[Finding]) -> String {
        findings
            .iter()
            .map(|finding| {
                format!(
                    "{}:{} breaks the rule {}",
                    finding.file.display(),
                    finding.line,
                    finding.rule
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn every_fixture_of_the_workspace_passes() {
        let root = workspace();
        let found = fixtures(root).expect("the fixtures of the workspace are found");
        for folder in [
            "crates/hive-core/golden",
            "crates/hive-testkit/src/mock_api/examples",
        ] {
            let folder = root.join(folder);
            assert!(
                found.iter().any(|file| file.starts_with(&folder)),
                "no fixture is found under {}",
                folder.display()
            );
        }
        assert!(
            found
                .iter()
                .all(|file| file.extension().is_none_or(|ending| ending != "rs")),
            "a source file of Rust is no fixture"
        );
        // The error of a check that does not run says what did not read: a fixture, or the file
        // of the person's names.
        let findings = check_all(root).expect("the check of the fixtures of the workspace runs");
        assert!(
            findings.is_empty(),
            "fixtures of the workspace break the rules of scrub::check:\n{}",
            listed(&findings)
        );
    }

    #[test]
    fn a_machine_of_stock_names_fails_no_fixture() {
        // R4's sixth experiment: the check of every fixture on a machine whose user is `node`,
        // as in the images of Node, and whose name is `hive`, the name of the project.
        let stock = [
            "root",
            "node",
            "runner",
            "vscode",
            "codespace",
            "gitpod",
            "ubuntu",
            "admin",
            "user",
            "hive",
        ];
        let root = fs::canonicalize(workspace()).expect("the root of the checkout");
        let names: Vec<String> = stock.map(str::to_owned).into();
        let findings = check_all_with(&root, &names).expect("the fixtures of the workspace read");
        assert!(
            findings.is_empty(),
            "a stock name of a machine is found in fixtures that hold no name of a person's:\n{}",
            listed(&findings)
        );
        // Nor are they taken from the machine where its user and its host are named so.
        let vars = |name: &str| match name {
            "USER" => Some("node".to_owned()),
            "USERNAME" => Some("Runner".to_owned()),
            "HOME" => Some("/home/vscode".to_owned()),
            "USERPROFILE" => Some(r"C:\Users\codespace".to_owned()),
            "COMPUTERNAME" => Some("HIVE".to_owned()),
            "HOSTNAME" => Some("gitpod".to_owned()),
            _ => None,
        };
        assert_eq!(
            own_names_of(vars, || Ok(vec!["hive.local\n".to_owned()]), Some(&root))
                .expect("the names of the machine"),
            ["hive.local"],
            "a stock name of a user or a host is not looked for, and a longer name is"
        );
    }

    #[test]
    fn a_home_folder_of_another_owner_is_found_on_each_system() {
        for line in [
            "/home/someone/work",
            "/Users/someone/work",
            r"C:\Users\someone\work",
            r#"{"path":"C:\\Users\\someone\\work"}"#,
            "C:/Users/someone/work",
            r"D:\users\someone",
            "/c/Users/someone/work",
            "/mnt/c/Users/someone/work",
            r#"{"path":"\/home\/someone"}"#,
            r"C:\Users\Someone Else\work",
            // R4's second experiment and the forms of its second miss.
            r"C:\USERS\someone",
            "/USERS/someone",
            "/HOME/someone/work",
            r"C:\Users\Žorblax",
            "/home/Øvexmor/notes",
            "/home/7someone",
            "/homes/someone",
            r#"{"p":"\u002fhome\u002fsomeone"}"#,
            r#"{"p":"C:\u005cUsers\u005csomeone"}"#,
            "/files?path=%2Fhome%2Fsomeone%2Fx",
            "file=C%3A%5CUsers%5Csomeone",
            "home/someone/x",
            "a home/someone",
            r#"{"entry":"Users/someone/notes.md"}"#,
            "~someone/notes",
            r#"{"cwd":"~someone\\work"}"#,
            r"C:\Documents and Settings\someone",
            "/home/dev/../someone",
            r"C:\Users\dev\work\..\..\someone",
            "~dev/../someone/x",
            // A folder of homes with nothing before it, and a backslash after it.
            r"Users\someone\notes",
            r#"{"entry":"Users\\someone\\notes"}"#,
            r#"{"entry":"home\/someone"}"#,
            r#"{"entry":"home\u005csomeone"}"#,
            "entry=home%5Csomeone",
        ] {
            assert_eq!(broken(loose(), line, &[]), [(1, "home")], "{line}");
        }
        // A home on a share of a network names its host as well.
        for line in [
            r"\\fs\homes\someone",
            r"\\fs\home$\someone",
            r"\\fs\users$\someone",
            r#"{"path":"\\\\fs\\home$\\someone"}"#,
        ] {
            assert_eq!(
                broken(loose(), line, &[]),
                [(1, "home"), (1, "address")],
                "{line}"
            );
        }
        for line in [
            "/home/dev/work",
            "/Users/dev/.alder",
            r"C:\Users\dev\alder",
            r#"{"path":"C:\\Users\\dev\\alder.rs"}"#,
            r"C:\Users\Public\alder",
            "/Users/Shared/alder",
            r"C:\Users\Default User\alder",
            r"C:\Users\All Users\alder",
            "C:/Users/All Users/alder",
            r#"{"path":"C:\\Users\\ALL USERS\\alder"}"#,
            r"C:\Documents and Settings\All Users\alder",
            "/home",
            "/home/ and more",
            "/home/dev/../dev/alder",
            "/home/dev/alder/../birch",
            "/home/dev/../../etc",
            r#"{"text":"went home\nthen to work"}"#,
            r#"{"text":"the users\tnow"}"#,
            r#"{"text":"at home\r\nnext"}"#,
            r#"{"text":"the users\"said so"}"#,
            r#"{"text":"home\u0041"}"#,
            "$HOME/work",
            "%USERPROFILE%/work",
            "~/notes",
            "~dev/notes",
            r#"{"t":"~gv"}"#,
            "myhome/someone",
            r#"{"p":"\u002fhome\u002fdev\u002falder"}"#,
            r#"{"p":"C:\u005cUsers\u005cdev\u005calder"}"#,
            "/home/.cache",
        ] {
            assert!(broken(loose(), line, &[]).is_empty(), "{line}");
        }
    }

    #[test]
    fn a_planted_value_is_found() {
        let value = planted::value("file", 12);
        let hex: String = value.bytes().map(|byte| format!("{byte:02x}")).collect();
        for line in [
            value.clone(),
            value.to_uppercase(),
            format!(r#"{{"text":"read {value} twice"}}"#),
            hex,
            planted::base64(format!("x{value}").as_bytes()),
        ] {
            assert_eq!(broken(loose(), &line, &[]), [(1, "planted")], "{line}");
        }
        assert_eq!(
            broken(loose(), &format!("one\ntwo\n{value}\n"), &[]),
            [(3, "planted")],
            "a finding names its line"
        );
        // A scenario plants on purpose, and the other rules still hold it.
        let scenario = Path::new("crates/hive-testkit/scenarios/planting.yaml");
        assert!(broken(scenario, &format!("prompt: {value}"), &[]).is_empty());
        assert_eq!(
            broken(scenario, &format!("prompt: {value} in /home/someone"), &[]),
            [(1, "home")]
        );
    }

    #[test]
    fn the_planted_exemption_holds_for_the_scenarios_of_a_crate_alone() {
        // R4's fifth experiment, in a checkout that itself lies under a folder `scenarios`.
        let scratch = Scratch::new("exempt");
        let root = scratch.0.join("scenarios").join("checkout");
        let value = planted::value("prompt", 5);
        let files = [
            ("crates/kit/scenarios/planting.yaml", false),
            ("crates/kit/scenarios/more/planting.yaml", false),
            ("crates/kit/fixtures/scenarios/x.jsonl", true),
            ("crates/kit/fixtures/plain.jsonl", true),
            ("crates/kit/scenarios/recorded/stream.jsonl", true),
            ("ui/scenarios/x.json", true),
        ];
        for (file, _) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a fixture has a folder"))
                .expect("a folder is made");
            fs::write(&path, format!("{value}\n")).expect("a fixture is written");
        }
        // A recording scrubbed into a folder of scenarios is no scenario.
        fs::write(
            root.join("crates/kit/scenarios/recorded").join(SCRUBBED),
            "{}",
        )
        .expect("the fixture says how");
        let planted: Vec<PathBuf> = check_all(&root)
            .expect("the checkout reads")
            .into_iter()
            .filter(|finding| finding.rule == "planted")
            .map(|finding| finding.file)
            .collect();
        let found: Vec<PathBuf> = files
            .iter()
            .filter(|(_, found)| *found)
            .map(|(file, _)| PathBuf::from(file))
            .collect();
        let mut wanted = found.clone();
        wanted.sort();
        assert_eq!(planted, wanted);
    }

    #[test]
    fn the_walk_reads_every_fixture_folder_from_the_root_of_the_checkout() {
        // R4's fourth experiment and the folders that the walk missed.
        let scratch = Scratch::new("walk");
        let root = scratch.0.join("checkout");
        let read = [
            "crates/kit/fixtures/install/.claude/settings.json",
            "crates/kit/fixtures/install/target/settings.json",
            "crates/kit/Golden/upper.json",
            "crates/kit/tests/data.json",
            "crates/kit/testdata/data.txt",
            "crates/kit/recorded/scrubbed.json",
            "crates/kit/recorded/stream.jsonl",
            "ui/src/components/fixtures/card.json",
            "tools/ci/TestData/run.log",
        ];
        let left = [
            "crates/kit/tests/it.rs",
            "crates/kit/src/golden/mod.rs",
            "crates/kit/notes.json",
            "ui/node_modules/x/fixtures/pkg.json",
            "target/fixtures/built.json",
            "crates/kit/target/fixtures/built.json",
            ".git/fixtures/object.json",
            "docs/examples/page.md",
        ];
        for file in read.iter().chain(&left) {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a file has a folder"))
                .expect("a folder is made");
            fs::write(&path, "{}\n").expect("a file is written");
        }
        let mut wanted: Vec<PathBuf> = read.iter().map(|file| root.join(file)).collect();
        // The walk follows no link, and lists each that it meets, which the check finds.
        let pointed = scratch.0.join("elsewhere");
        fs::create_dir_all(&pointed).expect("a folder outside the checkout is made");
        fs::write(pointed.join("private.json"), "{}\n").expect("a file outside is written");
        let linked = root.join("crates/kit/fixtures/linked");
        link(&pointed, &linked);
        wanted.push(linked);
        wanted.sort();
        assert_eq!(fixtures(&root).expect("the checkout is walked"), wanted);
        let links: Vec<(PathBuf, u64)> = check_all(&root)
            .expect("the checkout reads")
            .into_iter()
            .filter(|finding| finding.rule == "link")
            .map(|finding| (finding.file, finding.line))
            .collect();
        assert_eq!(links, [(PathBuf::from("crates/kit/fixtures/linked"), 0)]);
    }

    /// Makes a symbolic link to a folder: a link of the system, or on Windows, where a link needs
    /// a right that a person may not hold, a junction, which the walk meets as a link as well.
    fn link(target: &Path, link: &Path) {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).expect("a link is made");
        }
        #[cfg(windows)]
        {
            if std::os::windows::fs::symlink_dir(target, link).is_err() {
                junction(target, link);
            }
        }
    }

    /// Makes a junction, which needs no right. `mklink` reads a `/` as the start of a switch, so
    /// each path is written again from its parts, with the separator of the system alone.
    #[cfg(windows)]
    fn junction(target: &Path, link: &Path) {
        let link: PathBuf = link.components().collect();
        let target: PathBuf = target.components().collect();
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(&target)
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }

    /// The fallback of `link` is held on every Windows node, and not only where the person may
    /// not make a link of the system: the walk meets a junction as a link.
    #[cfg(windows)]
    #[test]
    fn a_junction_is_made_of_paths_with_either_separator_and_the_walk_meets_it_as_a_link() {
        let scratch = Scratch::new("junction");
        let root = scratch.0.join("checkout");
        let pointed = scratch.0.join("elsewhere");
        fs::create_dir_all(&pointed).expect("a folder outside the checkout is made");
        fs::create_dir_all(root.join("crates/kit/fixtures")).expect("a folder is made");
        junction(&pointed, &root.join("crates/kit/fixtures/linked"));

        let links: Vec<PathBuf> = check_all(&root)
            .expect("the checkout reads")
            .into_iter()
            .filter(|finding| finding.rule == "link")
            .map(|finding| finding.file)
            .collect();
        assert_eq!(links, [PathBuf::from("crates/kit/fixtures/linked")]);
    }

    #[test]
    fn a_file_that_is_no_text_of_utf_8_is_found() {
        // R4's third experiment: a home folder written in UTF-16, as Windows PowerShell 5 writes
        // with `>`, which no other rule reads.
        let utf_16: Vec<u8> = "\u{feff}C:\\Users\\someone\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let packed = [0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03];
        for bytes in [utf_16.as_slice(), &packed, b"text\0and more\n", b"\xff\xfe"] {
            let findings: Vec<(u64, &str)> = check(loose(), bytes, None, &[])
                .into_iter()
                .map(|finding| (finding.line, finding.rule))
                .collect();
            assert_eq!(findings, [(0, "unread")], "{bytes:?}");
        }
        for text in ["\u{feff}{\"a\":1}\n", "plain text\n", ""] {
            assert!(broken(loose(), text, &[]).is_empty(), "{text:?}");
        }
    }

    #[test]
    fn the_words_of_a_file_are_read_against_the_root_of_its_checkout() {
        // R4's fifth note: a file named from the root of its checkout has its scrubbed.json read
        // there, and never in the working folder; a text of no checkout has none.
        let scratch = Scratch::new("root");
        let fixture = scratch.0.join("fixture");
        fs::create_dir_all(&fixture).expect("a fixture folder is made");
        fs::write(
            fixture.join(SCRUBBED),
            format!(
                r#"{{"scrubbed": {SCRUBBED_FORM}, "rules": [["who", "person"]], "recording": [], "replaced": {{}}, "kept": 0, "keys": 0}}"#
            ),
        )
        .expect("the fixture says how");
        let file = Path::new("fixture/stream.jsonl");
        let line = br#"{"who":"zorblax"}"#;
        let rules = |root: Option<&Path>| -> Vec<(u64, &str)> {
            check(file, line, root, &[])
                .into_iter()
                .map(|finding| (finding.line, finding.rule))
                .collect()
        };
        assert_eq!(rules(Some(&scratch.0)), [(1, "words")]);
        assert!(rules(None).is_empty());
    }

    #[test]
    fn an_address_outside_the_example_names_is_found() {
        for line in [
            "write to someone@mail.place.zz",
            "https://build.place.zz/runs",
            "http://server:8080/x",
            "ws://user:pass@relay.place.zz",
            "from 100.64.1.2 on",
            "the node at 10.1.2.3:22",
            "fd00::1",
            "[fe80::1a2b:3c4d]:443",
            "2e7b:91c4::5",
            "fec0::7",
            "::ffff:a01:203",
            "64:ff9b::a01:203",
            // R4's seventh note: a host alone, an account at a host with no dot, a host of a
            // Windows network, and the address of a network card.
            "the build ran on build01.zorblax.local",
            r#"{"host":"ci.zorblax.com"}"#,
            "mirror at pkgs.corp:8443",
            "db.zorblax.internal",
            "via someone@buildbox",
            "scp notes someone@buildbox:/srv",
            r"\\fileserver\share\notes",
            r#"{"path":"\\\\fileserver\\share"}"#,
            "00:1a:2b:3c:4d:5e",
            "card 00-1A-2B-3C-4D-5E up",
        ] {
            assert_eq!(broken(loose(), line, &[]), [(1, "address")], "{line}");
        }
        for line in [
            "someone@mail.example",
            "dev@host.test",
            "dev@host.invalid",
            "dev@example.com",
            "https://api.example.test/v1",
            "https://docs.example.org/x",
            "http://localhost:8080",
            "http://127.0.0.1:3000",
            "http://[::1]:80",
            "0.0.0.0",
            "192.0.2.10 198.51.100.7 203.0.113.200",
            "2001:db8::1",
            "3fff:0:1::5",
            "::ffff:7f00:1",
            "64:ff9b::c000:20a",
            "ff02::1",
            "a :: b",
            r#"{"model":"^b::(b'2P","ticket":"H_\\@3::{_.I"}"#,
            "version 1.2.3.4.5",
            "v1.2.3.4",
            "300.1.1.1",
            "hive_core::event::Kind",
            "at 08:00:00",
            "serde@1.0.229",
            "dev@localhost",
            "npx create-app@latest",
            "an ASP.NET page",
            "notes.md and main.rs",
            "docs.example.com",
            "a.community of x.organic",
            "hive.com.alder",
            r#"{"path":"\\Windows\\System32"}"#,
            "00:00:5e:00:53:01",
            "00:00:00:00:00:00",
            "6f1c2a9e-0b7d-4e3a-9c5f-2d8e1b4a7c30",
            "b@eUOZ and f@tYY",
        ] {
            assert!(
                broken(loose(), line, &[]).is_empty(),
                "{line}: {:?}",
                broken(loose(), line, &[])
            );
        }
    }

    #[test]
    fn the_form_of_a_key_is_found() {
        // Each key is put together here, so that no text of the repository has the form of one.
        for key in [
            format!("sk-{}-api03-{}", "ant", "Ab1_".repeat(6)),
            format!("sk-{}-{}", "proj", "Ab1-".repeat(6)),
            format!("sk-{}", "aB3".repeat(8)),
            format!("gh{}_{}", "p", "a1B".repeat(12)),
            format!("github_{}_{}", "pat", "A1b_".repeat(6)),
            format!("AK{}{}", "IA", "A1B2".repeat(4)),
            format!("AI{}{}", "za", "Ab1-_".repeat(7)),
            format!("xox{}-{}", "b", "1234-abcd".repeat(2)),
            format!("sk_{}_{}", "live", "Ab1".repeat(8)),
            format!("gl{}-{}", "pat", "Ab1_-".repeat(4)),
            format!("npm_{}", "Ab1".repeat(12)),
            format!("-----BEGIN {} PRIVATE KEY-----", "OPENSSH"),
            format!(
                "ey{}.ey{}.{}",
                "J0eXAiOiJKV1Qi", "Jwb2ludCI6MX0", "c2lnbmVkLXdpdGg"
            ),
            // R4's seventh note: a token of no known form after `Bearer`, and a secret key of
            // AWS after its name and alone.
            format!("Bearer {}", "zQ9.x_7-".repeat(3)),
            format!("{}{}", "q7Zr2Lw/Xp4Nv8Tk1Bm5", "Hs5Df3Gj6/Kl0Qa9We2R"),
        ] {
            assert_eq!(
                broken(loose(), &format!(r#"{{"token":"{key}"}}"#), &[]),
                [(1, "key")],
                "{key}"
            );
        }
        let secret = "q".repeat(40);
        for line in [
            format!("aws_secret_access_key = {secret}"),
            format!(r#"{{"SecretAccessKey": "{secret}"}}"#),
            format!("AWS_SECRET_ACCESS_KEY={secret}"),
            format!("Authorization: bearer {}", "a".repeat(24)),
        ] {
            assert_eq!(broken(loose(), &line, &[]), [(1, "key")], "{line}");
        }
        for line in [
            format!("___sk-vc_{}", "a".repeat(30)),
            format!("risk-{}", "assessment".repeat(3)),
            format!("sk-{}", "a".repeat(30)),
            format!("task-{}", "Ab1".repeat(10)),
            "the BEGIN of a PRIVATE talk".to_owned(),
            "a bearer token is sent".to_owned(),
            format!("Bearer {SECRET}"),
            format!("commit {}", "0123456789abcdef0123".repeat(2)),
            "AlderBirch".repeat(4),
            format!("in crates/{}", "Alder2/Birch3/Cedar/Dune/EmberFer"),
            "Ab1+".repeat(12),
        ] {
            assert!(broken(loose(), &line, &[]).is_empty(), "{line}");
        }
    }

    #[test]
    fn a_word_outside_the_list_is_found_in_a_scrubbed_fixture() {
        let scratch = Scratch::new("words");

        // A fixture that the scrubber writes passes every rule.
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake","system":"linux","note":"made by someone at home"}"#,
        )
        .expect("the recording is described");
        let line = |count: u64, step: Step| {
            serde_json::to_string(&Line {
                fake: LINE,
                harness: HARNESS.to_owned(),
                version: Some("1.4.2".to_owned()),
                session: "6f1c2a9e-0b7d-4e3a-9c5f-2d8e1b4a7c30".to_owned(),
                parent: None,
                model: "model-a".to_owned(),
                workspace: "/home/someone/work/shop".to_owned(),
                at_ms: 1_767_225_600_000,
                count,
                turn: Some(count),
                moment: Moment::After,
                step,
            })
            .expect("a line writes")
        };
        fs::write(
            recording.join("stream.jsonl"),
            format!(
                "{}\n{}\n",
                line(
                    0,
                    Step::Prompt {
                        text: "read the notes of someone in /home/someone/notes.md\nand at someone@mail.place.zz".to_owned(), nobody: false,
                    }
                ),
                line(1, Step::Stop)
            ),
        )
        .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        let own = vec!["someone".to_owned()];
        Scrubber::new(Rules::native(), own.clone())
            .folder(&recording, &fixture)
            .expect("the recording scrubs");
        for entry in fs::read_dir(&fixture).expect("the fixture is written") {
            let file = entry.expect("a file of the fixture").path();
            let bytes = fs::read(&file).expect("a file reads");
            let findings = check(&file, &bytes, Some(Path::new("")), &own);
            assert!(
                findings.is_empty(),
                "{} of a scrubbed fixture breaks a rule: {findings:?}",
                file.display(),
            );
        }

        // A word, a name or a key outside the lists, written into it by hand, is found by its
        // line.
        let named = scratch.0.join("named");
        fs::create_dir_all(&named).expect("a fixture folder is made");
        let described = |form: u64| {
            format!(
                r#"{{"scrubbed": {form}, "rules": [["who", "person"], ["said", "text"], ["at", "time"]], "recording": [], "replaced": {{}}, "kept": 0, "keys": 0}}"#
            )
        };
        fs::write(named.join(SCRUBBED), described(SCRUBBED_FORM)).expect("the fixture says how");
        let lines = [
            r#"{"who":"dev","said":"alder birch","at":"2030-01-07T08:00:00Z"}"#,
            r#"{"who":"zorblax","said":"alder"}"#,
            r#"{"who":"reviewer","said":"alder quillon"}"#,
            r#"{"who":"operator-2","said":"","alder":{"birch":"oak juniper-3"}}"#,
            "no json",
            r#"{"alder":{"birch":"oak and pine"}}"#,
            // R4's first experiment, an object keyed by a path, kept by hand.
            r#"{"files":{"/srv/clients/zorblax/payroll.xlsx":{"version":1}}}"#,
            r#"{"alder":{"Øvexmor Quill":"alder"}}"#,
            r#"{"cedar":{"dune":{"ember":0}},"":true}"#,
        ];
        let stream = named.join("stream.jsonl");
        let text = lines.join("\n") + "\n";
        assert_eq!(
            broken(&stream, &text, &[]),
            [
                (2, "words"),
                (3, "words"),
                (5, "words"),
                (6, "words"),
                (7, "words"),
                (8, "words")
            ]
        );
        // Outside a scrubbed fixture the rule does not hold.
        assert!(broken(loose(), &text, &[]).is_empty());
        // Where the fixture's scrubbed.json does not read, or is of a scrubber that kept every
        // key, no file of it passes.
        for scrubbed in ["{".to_owned(), described(1)] {
            fs::write(named.join(SCRUBBED), scrubbed).expect("another scrubbed.json");
            assert_eq!(broken(&stream, lines[0], &[]), [(0, "words")]);
        }
    }

    #[test]
    fn a_kept_phrase_is_one_that_its_rule_names() {
        let scratch = Scratch::new("phrases");
        let described = |rules: &str| {
            format!(
                r#"{{"scrubbed": {SCRUBBED_FORM}, "rules": [{rules}], "recording": [], "replaced": {{}}, "kept": 0, "keys": 0}}"#
            )
        };
        let named = r#"["[].waitingFor", "text", ["permission prompt", "input needed"]], ["[].state", "keep"], ["[].note", "text", []]"#;
        fs::write(scratch.0.join(SCRUBBED), described(named)).expect("the fixture says how");
        let lines = [
            r#"[{"waitingFor":"permission prompt","state":"blocked"},{"waitingFor":"input needed"}]"#,
            // Invented text, as the scrubber writes a text that the rule does not name.
            r#"[{"waitingFor":"alder birch","state":"done","note":"alder"}]"#,
            // A word that the rule does not name, which the scrubber replaces.
            r#"[{"waitingFor":"worker"}]"#,
            // A phrase that the rule does not name, or that is written otherwise.
            r#"[{"waitingFor":"zorblax prompt"}]"#,
            r#"[{"waitingFor":"permission  prompt"}]"#,
            r#"[{"waitingFor":"Permission prompt"}]"#,
            // A phrase under a rule that names none.
            r#"[{"state":"permission prompt"}]"#,
            // A phrase at a path that no rule names, under a key that is an invented word.
            r#"{"alder":"permission prompt"}"#,
        ];
        let stream = scratch.0.join("stream.jsonl");
        let text = lines.join("\n") + "\n";
        assert_eq!(
            broken(&stream, &text, &[]),
            (3..=8).map(|line| (line, "words")).collect::<Vec<_>>()
        );
        // Rules whose phrases are no phrases of a harness, or that name phrases under a class
        // other than `text`, do not read, and no file of the fixture passes.
        for rules in [
            r#"["[].waitingFor", "text", ["permission  prompt"]]"#,
            r#"["[].waitingFor", "text", ["at /home/zorblax"]]"#,
            r#"["[].waitingFor", "text", [""]]"#,
            r#"["[].waitingFor", "text", "permission prompt"]"#,
            r#"["[].waitingFor", "text", [7]]"#,
            r#"["[].waitingFor", "keep", ["permission prompt"]]"#,
            r#"["[].waitingFor", "text", ["permission prompt"], []]"#,
            r#"["[].waitingFor"]"#,
        ] {
            fs::write(scratch.0.join(SCRUBBED), described(rules)).expect("another scrubbed.json");
            assert_eq!(broken(&stream, lines[1], &[]), [(0, "words")], "{rules}");
        }
    }

    #[test]
    fn every_class_is_held_to_the_form_that_the_scrubber_writes() {
        let scratch = Scratch::new("classes");
        // One rule for each class, keyed by the word of the class.
        let rules = Rules(
            Class::ALL
                .iter()
                .map(|class| (class.spelling().to_owned(), *class))
                .collect(),
        );
        let described = serde_json::json!({
            "scrubbed": SCRUBBED_FORM,
            "rules": rules.0.iter().map(|(path, class)| [path.as_str(), class.spelling()]).collect::<Vec<_>>(),
            "recording": [],
            "replaced": {},
            "kept": 0,
            "keys": 0,
        });
        fs::write(scratch.0.join(SCRUBBED), described.to_string()).expect("the fixture says how");
        // What the scrubber writes of a value of each class passes.
        let written = Scrubber::new(rules, Vec::new())
            .line(
                r#"{"keep":"opus-5.5","id":"toolu_01zorblax","path":"/home/zorblax/cv.smith","tool":"mcp__zorblax__payroll","model":"projects/zorblax/models/opus-5.5","person":"Zorblax Quill","node":"zorblax-laptop","project":"payroll","account":"zorblax@example.com","text":"said by zorblax","time":"2026-12-09T10:00:00+01:00","secret":"hunter2"}"#,
                &mut Report::default(),
            )
            .expect("the line scrubs");
        // A value written into it by hand, of no form that the scrubber writes for its class, is
        // found by its line.
        let lines = [
            written.as_str(),
            r#"{"keep":"2.0.31 (zorblax build)"}"#,
            r#"{"id":"zorblax-77"}"#,
            r#"{"path":"/home/dev/zorblax/payroll.xlsx"}"#,
            r#"{"path":"/home/dev/alder/birch.smith"}"#,
            r#"{"tool":"mcp__zorblax__alder"}"#,
            r#"{"model":"projects/zorblax/models/opus-5.5"}"#,
            r#"{"person":"zorblax"}"#,
            r#"{"text":"alder zorblax"}"#,
            r#"{"time":"last tuesday at zorblax"}"#,
            r#"{"secret":"hunter2"}"#,
            r#"{"text":7}"#,
            r#"{"keep":7,"id":3,"time":1733738400,"text":0,"path":0.0,"secret":null}"#,
        ];
        let text = lines.join("\n") + "\n";
        assert_eq!(
            broken(&scratch.0.join("stream.jsonl"), &text, &[]),
            (2..=12).map(|line| (line, "words")).collect::<Vec<_>>(),
            "{written}"
        );
    }

    #[test]
    fn the_own_names_come_from_the_machine_and_from_a_file_outside() {
        let scratch = Scratch::new("own");
        let repository = scratch.0.join("checkout");
        fs::create_dir_all(repository.join("crates")).expect("a checkout is made");
        let outside = scratch.0.join("names.txt");
        fs::write(&outside, "# the names of mine\nVexmor Quill\n\nab\nalder\n")
            .expect("the file of names is written");
        let inside = repository.join("names.txt");
        fs::write(&inside, "Vexmor\n").expect("a file of names inside");
        let vars = |ci: bool, file: Option<PathBuf>| {
            move |name: &str| -> Option<String> {
                match name {
                    "USER" => Some("zorblax".to_owned()),
                    "USERNAME" => Some("Zorblax".to_owned()),
                    "HOME" => Some("/home/zorblax".to_owned()),
                    "USERPROFILE" => Some(r"C:\Users\zorblax\".to_owned()),
                    "COMPUTERNAME" => Some("box-of-zorblax".to_owned()),
                    "CI" if ci => Some("true".to_owned()),
                    OWN_NAMES_VAR => file.as_ref().map(|file| file.display().to_string()),
                    _ => None,
                }
            }
        };
        let host = || Ok(vec!["box-of-zorblax\n".to_owned()]);
        assert_eq!(
            own_names_of(vars(false, None), host, Some(&repository))
                .expect("the names of the machine"),
            ["zorblax", "box-of-zorblax"]
        );
        // A name of a host that the system gives in full is looked for whole and by its first
        // label, which a text names alone.
        let full = || Ok(vec!["build-of-zorblax.corp.zorblax.example.\n".to_owned()]);
        assert_eq!(
            own_names_of(vars(false, None), full, Some(&repository))
                .expect("the names of the machine"),
            [
                "zorblax",
                "box-of-zorblax",
                "build-of-zorblax.corp.zorblax.example",
                "build-of-zorblax"
            ]
        );
        // On a runner of CI the names of the machine are none of the person's, and the system is
        // not asked for its host.
        let unasked =
            || -> io::Result<Vec<String>> { panic!("the system is asked for its host on CI") };
        assert!(
            own_names_of(vars(true, None), unasked, Some(&repository))
                .expect("no names")
                .is_empty()
        );
        // The file outside the repository adds its names, but a short one and an invented one.
        assert_eq!(
            own_names_of(
                vars(true, Some(outside)),
                || Ok(Vec::new()),
                Some(&repository)
            )
            .expect("the file's names"),
            ["Vexmor Quill"]
        );
        // A file inside the repository is refused: it would be committed with the names.
        assert!(matches!(
            own_names_of(vars(true, Some(inside.clone())), || Ok(Vec::new()), Some(&repository)),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput
        ));
        // R4's eighth note: a file of names that is not there fails with what is wrong, and not
        // as a fixture that does not read.
        let gone = scratch.0.join("gone.txt");
        let error = own_names_of(vars(true, Some(gone)), || Ok(Vec::new()), Some(&repository))
            .expect_err("a file of names that is not there");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(
            error.to_string().starts_with(&format!(
                "{OWN_NAMES_VAR} names a file of names that does not read"
            )),
            "{error}"
        );
        // A scrub refuses a file of names inside the checkout that will hold its fixture: the
        // nearest folder above the fixture that holds `.git`, the file of a worktree or the
        // folder of a clone.
        let fixture = repository
            .join("crates")
            .join("kit")
            .join("fixtures")
            .join("new");
        fs::write(repository.join(".git"), "gitdir: elsewhere\n").expect("a worktree is marked");
        assert_eq!(
            checkout_of(&fixture).expect("a path"),
            Some(repository.clone())
        );
        assert!(matches!(
            own_names_of(vars(true, Some(inside)), || Ok(Vec::new()), checkout_of(&fixture).expect("a path").as_deref()),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput
        ));
        fs::remove_file(repository.join(".git")).expect("the mark goes");
        fs::create_dir_all(repository.join(".git")).expect("a clone is marked");
        assert_eq!(
            checkout_of(&fixture).expect("a path"),
            Some(repository.clone())
        );
        assert!(
            checkout_of(&scratch.0.join("loose").join("new"))
                .expect("a path")
                .is_none_or(|checkout| !checkout.starts_with(&scratch.0)),
            "a fixture outside the checkout is in none of it"
        );
        // The rule finds them as whole words, in any case.
        assert_eq!(
            broken(
                loose(),
                "built on BOX-OF-ZORBLAX\nthe zorblaxes",
                &["box-of-zorblax".to_owned(), "zorblax".to_owned()]
            ),
            [(1, "own")]
        );
    }

    #[test]
    fn the_system_names_its_host() {
        // Windows, macOS and Linux each name the host, in a file or through the program
        // `hostname`, and so the scrub looks for its name on each.
        let names = host_names().expect("the program hostname ends");
        assert!(
            !names.is_empty()
                && names
                    .iter()
                    .all(|name| !name.is_empty() && name.trim() == name),
            "the system names its host: {} names",
            names.len()
        );
    }

    #[test]
    fn the_scrub_of_a_folder_asks_the_system_for_the_name_of_its_host() {
        // The environment of this scrub names nothing: no user, no host, and no runner of CI. The
        // name of the host that the recording holds can then come from the system alone, as the
        // scrub of a folder asks it (`own_names_for`). Nothing of the name is printed, so that the
        // output of the test holds no name of the machine.
        let names = host_names().expect("the system names its host");
        let Some(host) = names
            .iter()
            .map(|name| name.trim().trim_end_matches('.'))
            .flat_map(|name| [name, name.split('.').next().unwrap_or(name)])
            .find(|name| findable(name) && is_word_of_a_harness(name))
            .map(str::to_owned)
        else {
            // A host of a stock name, as `ubuntu`, is none of the person's, and is not looked for.
            return;
        };
        let scratch = Scratch::new("host");
        let recording = scratch.0.join("recording");
        fs::create_dir_all(&recording).expect("a recording folder is made");
        fs::write(
            recording.join("recording.json"),
            r#"{"harness":"hive-fake"}"#,
        )
        .expect("the recording is described");
        // The version of the harness is kept, and holds the name.
        let line = serde_json::to_string(&Line {
            fake: LINE,
            harness: HARNESS.to_owned(),
            version: Some(host),
            session: "6f1c2a9e".to_owned(),
            parent: None,
            model: "model-a".to_owned(),
            workspace: "/home/dev/work".to_owned(),
            at_ms: 1_767_225_600_000,
            count: 0,
            turn: Some(0),
            moment: Moment::After,
            step: Step::Stop,
        })
        .expect("a line writes");
        fs::write(recording.join("stream.jsonl"), format!("{line}\n"))
            .expect("the stream is written");
        let fixture = scratch.0.join("fixture");
        let refused = matches!(
            Scrubber::new(Rules::native(), Vec::new()).folder_in(
                &recording,
                &fixture,
                |_: &str| None
            ),
            Err(crate::scrub::NotScrubbed::StillHolds(..))
        );
        assert!(
            refused,
            "the scrub of a folder keeps the name of its host, which no variable of its environment named"
        );
        assert!(!fixture.exists(), "a scrub that fails writes nothing");
    }

    #[test]
    fn a_program_of_the_host_name_that_does_not_end_fails_the_names_in_time() {
        // A program that lasts five seconds, and one that prints an invented name at once.
        let program = |name: &str, args: &[&str]| {
            let mut program = Command::new(name);
            program.args(args);
            program
        };
        let (lasting, printing) = if cfg!(windows) {
            (
                program("ping", &["-n", "6", "127.0.0.1"]),
                program("cmd", &["/C", "echo box-of-zorblax"]),
            )
        } else {
            (
                program("sleep", &["5"]),
                program("echo", &["box-of-zorblax"]),
            )
        };
        let error = printed_host_name(lasting, Duration::from_millis(300))
            .expect_err("a program that lasts five seconds fails a wait of 300 ms");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert!(
            error.to_string().contains("did not end within 300ms"),
            "{error}"
        );
        let printed = printed_host_name(printing, Duration::from_secs(10))
            .expect("a program that ends at once is read");
        assert_eq!(printed.as_deref().map(str::trim), Some("box-of-zorblax"));
    }

    /// A name drawn for a test that is neither invented by the kit, nor an owner that is no
    /// person, nor a word of a finding.
    fn drawn_name() -> impl Strategy<Value = String> {
        "[a-z]{4,10}".prop_filter("a name that a finding cannot hold", |name| {
            findable(name)
                && !NO_OWNER.contains(&name.as_str())
                && !"crates/hive-testkit/fixtures/loose.jsonl Finding file line rule home planted address key words own"
                    .contains(name.as_str())
        })
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_finding_never_holds_what_it_found(
            name in drawn_name(),
            rule in 0..5_usize,
            around in "[a-z ]{0,8}",
        ) {
            let found = match rule {
                0 => format!("/home/{name}/notes"),
                1 => planted::value(&name, 3),
                2 => format!("{name}@mail.place.zz"),
                3 => format!("sk-{}-{name}{}", "ant", "Ab1_".repeat(5)),
                _ => name.clone(),
            };
            let findings = check(loose(), format!("{around} {found} {around}").as_bytes(), None, std::slice::from_ref(&name));
            prop_assert!(!findings.is_empty(), "{} is found", found);
            let printed = format!("{findings:?}");
            prop_assert!(!printed.contains(&name), "a finding holds what it found: {}", printed);
        }
    }
}
