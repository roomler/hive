//! `hive sanitize <file>`: the sanitizer, on a text. It is the function that masks at every door
//! (`crate::sanitizer`), with the values of the vault of the home, the patterns that ship with Hive and those that
//! `sanitizer.toml` adds. What that file allows passes here at once. At the doors of Hive it does once the person said
//! yes to its entry in the inbox, and the command names the lines of the entries that have none ([`yes`]).
//!
//! The text goes to the standard output, each value with its handle in its place and each secret of a
//! known form masked. What was found goes to the standard error, one line for each place, by the line
//! and the character at which it begins, and never the value. A second one in the line in which another ends has no
//! character, since that would tell how long the other is:
//!
//! ```text
//! notes.md:3:14: the value of `vault:shop/db`
//! notes.md:3: what looks like `github-token`
//! notes.md:7:1: what looks like `private-key`
//! ```
//!
//! What an entry of `sanitizer.toml` let pass is said on the standard error as well, by its place, with the time and
//! the note of the entry, since another than the person can have written it:
//!
//! ```text
//! notes.md:9:3: what looks like `github-token` passes by an entry of `sanitizer.toml` of 2026-12-24T22:40:00.000Z: a test
//! ```
//!
//! With `--check` the text is not printed, the lines are the output, and the command ends with 1 where
//! it found something, for a script that has to stop there. It ends so as well where an entry of `sanitizer.toml` does
//! not hold, since a script goes by the code and not all was looked for. With `--allow` the person says that what
//! stands at a place is no secret ([`allow`]), and with `--allow-file` that the sessions of one project may read the
//! file ([`allow_file`]).
//!
//! **Nothing that is unchecked is printed.** Where the home is not there, where its vault or its `sanitizer.toml`
//! cannot be read, where a text cannot be searched to its end, and where the file is no text of UTF-8, the command
//! prints none of it, says why and ends with 1. The vault is asked as the daemon asks it, so no store of the system asks the person.
//! No daemon is needed, but for `--allow-file`, which asks it for the project. Without one the command cannot say which
//! entries have a yes, and says that. Where the file has
//! an entry, a daemon that starts is waited for, before the text is read and before the person is asked anything, and
//! the command says how far the start is where the wait ends first ([`look::started`]).

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::ProjectView;
use hive_registry::file::Disk;
use hive_registry::kinds::sanitizer::FILE;
use hive_rules::sanitizer::rules::{Unsearched, names};
use hive_rules::sanitizer::{Masked, Place, mask};

use allow_file::Project;

use super::answer::terminal::{Own, Terminal};
use super::client::Api;
use super::code::Code;
use super::look::{self, Fault, Look};
use super::out::shown;
use super::out::text::printable;
use super::words::{Call, Command, Kind, Run, Value, Word};
use crate::daemon::command::in_a_session;
use crate::daemon::home;
use crate::daemon::hub::UNFILED;
use crate::daemon::ids::read_ids;
use crate::daemon::sources::{SystemClock, SystemEntropy};
use crate::sanitizer::consent::Entry;
use crate::sanitizer::place;
use crate::sanitizer::{Closed, HomeSanitizer, Known, Values, file_of, left_out};

mod allow;
mod allow_file;
#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod tests;
pub mod yes;

/// The most bytes of a text. A longer one would be held in memory several times over.
const MOST: u64 = 64 << 20;

/// The word for the standard input.
const INPUT: &str = "-";

/// The command.
pub const COMMAND: Command = Command {
    name: "sanitize",
    phase: 2,
    block: "B30",
    kind: Kind::Local,
    about: "The sanitizer, on a text.",
    words: &[
        Word {
            name: "--check",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints what it found and not the text, and ends with 1 where it found something.",
        },
        Word {
            name: "--allow",
            value: Value::Text("line:character"),
            many: false,
            required: false,
            about: "Says that what a pattern found at this place is no secret. It asks at the terminal.",
        },
        Word {
            name: "--allow-file",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Lets the sessions of one project read this one file, which a rule keeps from them. It asks at the terminal.",
        },
        Word {
            name: "--project",
            value: Value::Text("project"),
            many: false,
            required: false,
            about: "With --allow-file: the project, by its path or its id.",
        },
        Word {
            name: "--note",
            value: Value::Text("words"),
            many: false,
            required: false,
            about: "With --allow and --allow-file: what it is, for whoever reads sanitizer.toml.",
        },
        Word {
            name: "<file>",
            value: Value::Path,
            many: false,
            required: true,
            about: "The file, or - for the standard input.",
        },
    ],
    clashes: &[
        ("--check", "--allow"),
        ("--check", "--allow-file"),
        ("--check", "--project"),
        ("--check", "--note"),
        ("--allow", "--allow-file"),
        ("--allow", "--project"),
    ],
    subcommands: &[],
    run: Run::Parsed(run),
};

fn run(call: &mut Call<'_, '_>) -> Code {
    run_by(call, (&Own, in_a_session()), std::env::home_dir())
}

/// The same for the person at `terminal`, whose folder is `person`, below the process `harness` of a session where there is
/// one.
fn run_by(
    call: &mut Call<'_, '_>,
    (terminal, harness): (&dyn Terminal, Option<u32>),
    person: Option<PathBuf>,
) -> Code {
    let home = call.home;
    if !home.is_dir() {
        let _ = writeln!(
            call.errors,
            "{}: the home of Hive is not there, so nobody knows what to look for: {}",
            call.command(),
            printable(&home.display().to_string())
        );
        return Code::Failed;
    }
    let file = file_of(home, &Disk);
    let left_out = left_out(&file);
    let is_whole = left_out.is_none();
    let entries: Vec<Entry> = Entry::all(&file.adds).collect();
    let daemon = (!entries.is_empty()).then(|| look::started(home));
    if let Some(Err(fault @ (Fault::Starts { .. } | Fault::Refused { .. }))) = &daemon {
        let _ = writeln!(call.errors, "{}: {}", call.command(), fault.sentence());
    }
    let client = daemon.and_then(Result::ok);
    let yeses = client.and_then(|client| yes::given_by(&client, home, &entries));
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.adds_and_allows(file);
    let of_the_file = [
        left_out,
        yes::said(&entries, yeses.as_ref()),
        sanitizer.lifts_nothing(),
    ];
    for why in of_the_file.into_iter().flatten() {
        let _ = writeln!(call.errors, "{}: {why}", call.command());
    }
    let with_a_word = ["--allow", "--project", "--note"]
        .iter()
        .any(|word| call.parsed.one(word).is_some());
    if with_a_word || call.parsed.flag("--allow-file") {
        let default_home = home::home(None, person.clone());
        let here = allow::Here {
            terminal,
            harness,
            clock: &SystemClock,
            entropy: &SystemEntropy,
            projects: &|word| project_of(home, word),
            place: &|path, project| match read_ids(home) {
                Ok(Some(ids)) => place::given((home, ids), person.clone(), path, project.id),
                Ok(None) | Err(_) => place::Given::Unsaid,
            },
            yeses: yeses.as_ref(),
            default_home: default_home.as_deref(),
        };
        allowed(call, &sanitizer, &here)
    } else {
        let code = ran(call, &sanitizer);
        if is_whole || !call.parsed.flag("--check") {
            code
        } else {
            Code::Failed
        }
    }
}

/// The first revision of the API of which each daemon reads the entry of a file. The entry came into the file of the home while
/// the API was at 44, so a daemon that says 44 can be of before or of after it, and nothing else that it says tells the two
/// apart: it answers a read of events by a kind that it does not know as one of which there are none.
const READS_A_FILE: u32 = 45;

/// What is said where the daemon that runs can be one that does not know the entry of a file.
const OF_BEFORE: &str = "nothing was allowed: the daemon that runs is of a build that may not know an entry for a file, and one that does not know it closes its sanitizer over the whole file. hive daemon restart starts the daemon of this build.";

/// The one project of the home that `word` names, by the daemon, which knows them. It is asked for a file alone, whose
/// entry that daemon has to read.
fn project_of(home: &Path, word: &str) -> Result<Project, String> {
    let client = look::started(home).map_err(nothing_by)?;
    project_by(&client, word)
}

/// The same by the daemon `api`. One that is of before the entry of a file would take it for a fault of the whole file, and close
/// its sanitizer.
fn project_by(api: &dyn Api, word: &str) -> Result<Project, String> {
    let look = Look::open(api, Some(word)).map_err(nothing_by)?;
    if look.installation.typed.api.revision < READS_A_FILE {
        return Err(OF_BEFORE.to_owned());
    }
    one_of(look.projects.as_ref(), &look.tree)
}

/// What is said of `fault`, by which nothing was allowed.
fn nothing_by(fault: Fault) -> String {
    format!("nothing was allowed. {}", fault.sentence())
}

/// The project of `set`, where that is one, as `tree` has it.
fn one_of(set: Option<&ProjectSet>, tree: &[ProjectView]) -> Result<Project, String> {
    let mut named = set.into_iter().flat_map(|set| set.0.iter());
    let one = named.next().filter(|_| named.next().is_none());
    let one = one.and_then(|id| tree.iter().find(|view| view.project.id == *id));
    let one =
        one.ok_or("nothing was allowed: name one project with --project, by its path or its id")?;
    if one.path == UNFILED {
        return Err(format!(
            "nothing was allowed: `{UNFILED}` has the sessions that are in no project, so no file can be allowed for it: name a project that a `.hive/project.toml` declares"
        ));
    }
    Ok(Project {
        id: one.project.id,
        path: one.path.clone(),
    })
}

/// `hive sanitize <file> --allow`, and the same with `--allow-file`, with `sanitizer` as that of the home. Whether the command runs in a session is asked
/// by the question that `hive daemon start` asks, and no variable answers it.
fn allowed(call: &mut Call<'_, '_>, sanitizer: &HomeSanitizer, here: &allow::Here<'_>) -> Code {
    let done = allows(call, sanitizer, here);
    match done {
        Ok(said) => shown(call.out.text(&format!("{said}\n"))),
        Err(why) => {
            let _ = writeln!(call.errors, "{}: {why}", call.command());
            Code::Failed
        }
    }
}

fn allows(
    call: &mut Call<'_, '_>,
    sanitizer: &HomeSanitizer,
    here: &allow::Here<'_>,
) -> Result<String, String> {
    let file = call.parsed.one("<file>").unwrap_or_default().to_owned();
    let name = printable(&file);
    let one = |word: &str| call.parsed.one(word);
    let of_a_file = call.parsed.flag("--allow-file");
    let (what, words) = match (one("--allow"), one("--project"), one("--note")) {
        (None, Some(project), Some(note)) if of_a_file => ("a file", (project, note)),
        (Some(place), None, Some(note)) if !of_a_file => ("a text", (place, note)),
        _ if of_a_file => {
            return Err("--allow-file goes with --project and --note: the project whose sessions may read the file, and what it is".to_owned());
        }
        _ => {
            return Err("--allow and --note go together: a place, and what stands there. --project goes with --allow-file".to_owned());
        }
    };
    if let Some(process) = here.harness {
        return Err(format!(
            "Only the person allows {what}, and this command comes from a process of a session: it belongs to the process {process}, which runs that session. If you typed the command in the shell of that session yourself, run it in a terminal that no session started. Nothing was allowed."
        ));
    }
    if file == INPUT || !(here.terminal.answers() && here.terminal.shows()) {
        return Err(format!(
            "a person allows {what}, at a terminal and in a file: nothing was allowed"
        ));
    }
    let (first, note) = words;
    if of_a_file {
        let asked = allow_file::Asked {
            file: &file,
            project: first,
            note,
        };
        return allow_file::allow(call, &asked, sanitizer, here);
    }
    let text = File::open(Path::new(&file)).and_then(read);
    let text = text.map_err(|error| format!("{name}: {error}"))?;
    let text = std::str::from_utf8(&text)
        .map_err(|_| format!("{name}: it is no text of UTF-8, so it cannot be searched"))?;
    let asked = allow::Asked {
        name: &name,
        file: Path::new(&file),
        text,
        place: &printable(first),
        note,
    };
    allow::allow(call, &asked, sanitizer, here)
}

/// `hive sanitize` with `sanitizer` as that of the home.
fn ran(call: &mut Call<'_, '_>, sanitizer: &HomeSanitizer) -> Code {
    let file = call.parsed.one("<file>").unwrap_or_default().to_owned();
    let check = call.parsed.flag("--check");
    let read = if file == INPUT {
        read(&mut *call.input)
    } else {
        File::open(Path::new(&file)).and_then(read)
    };
    let said = match read {
        Ok(text) => searched(&printable(&file), &text, sanitizer),
        Err(error) => Said::none(format!("{}: {error}", printable(&file))),
    };
    let found = said.found.join("");
    let code = if check {
        shown(call.out.text(&found))
    } else {
        let _ = call.errors.write_all(found.as_bytes());
        said.text
            .map_or(Code::Failed, |text| shown(call.out.text(&text)))
    };
    let _ = call.errors.write_all(said.passed.join("").as_bytes());
    if let Some(why) = &said.why {
        let _ = writeln!(call.errors, "{}: {why}", call.command());
    }
    let stops = said.why.is_some() || check && !found.is_empty();
    if stops { Code::Failed } else { code }
}

/// The bytes of `from`, [`MOST`] of them at the most.
fn read(from: impl Read) -> io::Result<Vec<u8>> {
    let mut text = Vec::new();
    from.take(MOST + 1).read_to_end(&mut text)?;
    if text.len() as u64 > MOST {
        let why = format!("it is longer than {} MB", MOST >> 20);
        return Err(io::Error::other(why));
    }
    Ok(text)
}

/// What came of one text.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Said {
    /// The text as it may be shown, or `None` where nobody could check all of it.
    text: Option<String>,
    /// A line for each place at which something was found.
    found: Vec<String>,
    /// A line for each entry of the file of the home by which a place passed.
    passed: Vec<String>,
    /// Why nobody could check all of it.
    why: Option<String>,
}

impl Said {
    fn none(why: String) -> Self {
        Self {
            text: None,
            found: Vec::new(),
            passed: Vec::new(),
            why: Some(why),
        }
    }
}

/// What `sanitizer` says of `text`, the file `name`.
fn searched(name: &str, text: &[u8], sanitizer: &HomeSanitizer) -> Said {
    let Ok(text) = std::str::from_utf8(text) else {
        return Said::none(format!(
            "{name}: it is no text of UTF-8, so it cannot be searched"
        ));
    };
    sanitizer.ready();
    let (values, why) = match sanitizer.known() {
        Known::Now(values) => (Some(values), None),
        Known::Before { values, why } => (values, Some(why)),
    };
    let is_the_file = sanitizer.unread().is_some();
    let closed = why.map(|Closed(why)| {
        if is_the_file {
            format!("nobody could look for all there is in {name}: {why}")
        } else {
            format!("the vault cannot be read, so nobody looked for its values in {name}: {why}")
        }
    });
    let Some(values) = values else {
        return Said {
            text: None,
            found: Vec::new(),
            passed: Vec::new(),
            why: closed,
        };
    };
    match mask(text.as_bytes(), &*values) {
        Masked::Clean => Said {
            text: closed.is_none().then(|| text.to_owned()),
            found: Vec::new(),
            passed: passed((name, text), &[], (sanitizer, &values)),
            why: closed,
        },
        Masked::Held(held) => {
            let found = names(held.found(), &*values);
            let found = (!found.is_empty()).then(|| format!(", and in it stands {found}"));
            Said::none(format!(
                "{name}: it {}{}",
                Unsearched::from(held.why()).words(),
                found.unwrap_or_default()
            ))
        }
        Masked::Rewritten(rewritten) => {
            let mut at = Position::default();
            let mut ended = None;
            let passed = passed((name, text), rewritten.places(), (sanitizer, &values));
            let found = rewritten.places().iter().map(|place| {
                at.goes_to(text, place.was.start);
                let (line, sign) = (at.line, at.sign);
                // Where another ended in the line, the character would tell how long that one is.
                let sign = (ended != Some(line)).then(|| format!(":{sign}"));
                at.goes_to(text, place.was.end);
                ended = Some(at.line);
                let names = names(&place.secrets, &*values);
                format!("{name}:{line}{}: {names}\n", sign.unwrap_or_default())
            });
            let found = found.collect();
            let masked = String::from_utf8(rewritten.into_text()).ok();
            Said {
                text: masked.filter(|_| closed.is_none()),
                found,
                passed,
                why: closed,
            }
        }
    }
}

/// The lines for what `sanitizer` let pass in `text`, the file `name`, by an entry of the file of the home. A place
/// that is masked all the same, as one of `found`, did not pass. A note is masked by `values` as every text is.
fn passed(
    (name, text): (&str, &str),
    found: &[Place],
    (sanitizer, values): (&HomeSanitizer, &Values),
) -> Vec<String> {
    let mut at = Position::default();
    let mut before = Position::default();
    let mut lines = Vec::new();
    for (place, entries) in sanitizer.passed(text.as_bytes()) {
        let ended = found.partition_point(|one| one.was.end <= place.start);
        let is_masked = (found.get(ended))
            .is_some_and(|one| one.was.start <= place.start && place.end <= one.was.end);
        if is_masked {
            continue;
        }
        at.goes_to(text, place.start);
        // Where a secret ended in the line, the character would tell how long that one is.
        let last = ended.checked_sub(1).map(|last| found[last].was.end);
        let hides = last.is_some_and(|end| {
            before.goes_to(text, end);
            before.line == at.line
        });
        let sign = if hides {
            String::new()
        } else {
            format!(":{}", at.sign)
        };
        let line = at.line;
        for entry in entries {
            let note = match mask(entry.note.as_bytes(), values) {
                Masked::Clean => printable(&entry.note).into_owned(),
                _ => "its note is not shown, since a secret stands in it".to_owned(),
            };
            lines.push(format!(
                "{name}:{line}{sign}: what looks like `{}` passes by an entry of `{FILE}` of {}: {note}\n",
                entry.pattern, entry.at
            ));
        }
    }
    lines
}

/// A place in a text, by its line and its character in the line, each from 1.
#[derive(Clone, Copy, Debug)]
struct Position {
    byte: usize,
    line: usize,
    sign: usize,
}

impl Default for Position {
    fn default() -> Self {
        Self {
            byte: 0,
            line: 1,
            sign: 1,
        }
    }
}

impl Position {
    /// Goes on to the byte `to` of `text`, so that all the places of a text are told in one pass of it.
    fn goes_to(&mut self, text: &str, to: usize) {
        for sign in text.get(self.byte..to).unwrap_or_default().chars() {
            if sign == '\n' {
                self.line += 1;
                self.sign = 1;
            } else {
                self.sign += 1;
            }
        }
        self.byte = self.byte.max(to);
    }
}
