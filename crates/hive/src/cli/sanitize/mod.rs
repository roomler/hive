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
//! stands at a place is no secret ([`allow`]).
//!
//! **Nothing that is unchecked is printed.** Where the home is not there, where its vault or its `sanitizer.toml`
//! cannot be read, where a text cannot be searched to its end, and where the file is no text of UTF-8, the command
//! prints none of it, says why and ends with 1. The vault is asked as the daemon asks it, so no store of the system asks the person.
//! No daemon is needed. Without one the command cannot say which entries have a yes, and says that. Where the file has
//! an entry, a daemon that starts is waited for, before the text is read and before the person is asked anything, and
//! the command says how far the start is where the wait ends first ([`look::started`]).

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use hive_registry::file::Disk;
use hive_registry::kinds::sanitizer::FILE;
use hive_rules::sanitizer::rules::{Unsearched, names};
use hive_rules::sanitizer::{Masked, Place, mask};

use super::answer::terminal::Own;
use super::code::Code;
use super::look::{self, Fault};
use super::out::shown;
use super::out::text::printable;
use super::words::{Call, Command, Kind, Run, Value, Word};
use crate::daemon::command::in_a_session;
use crate::daemon::sources::{SystemClock, SystemEntropy};
use crate::sanitizer::{Closed, HomeSanitizer, Known, Values, file_of, left_out};

mod allow;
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
            name: "--note",
            value: Value::Text("words"),
            many: false,
            required: false,
            about: "With --allow: what the text is, for whoever reads sanitizer.toml.",
        },
        Word {
            name: "<file>",
            value: Value::Path,
            many: false,
            required: true,
            about: "The file, or - for the standard input.",
        },
    ],
    clashes: &[("--check", "--allow"), ("--check", "--note")],
    subcommands: &[],
    run: Run::Parsed(run),
};

fn run(call: &mut Call<'_, '_>) -> Code {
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
    let texts = file.adds.allowed.clone();
    let daemon = (!texts.is_empty()).then(|| look::started(home));
    if let Some(Err(fault @ (Fault::Starts { .. } | Fault::Refused { .. }))) = &daemon {
        let _ = writeln!(call.errors, "{}: {}", call.command(), fault.sentence());
    }
    let client = daemon.and_then(Result::ok);
    let yeses = client.and_then(|client| yes::given_by(&client, home, &texts));
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.adds_and_allows(file);
    let of_the_file = [
        left_out,
        yes::said(&texts, yeses.as_ref()),
        sanitizer.lifts_nothing(),
    ];
    for why in of_the_file.into_iter().flatten() {
        let _ = writeln!(call.errors, "{}: {why}", call.command());
    }
    if call.parsed.one("--allow").is_some() || call.parsed.one("--note").is_some() {
        let here = allow::Here {
            terminal: &Own,
            harness: in_a_session(),
            clock: &SystemClock,
            entropy: &SystemEntropy,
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

/// `hive sanitize <file> --allow` with `sanitizer` as that of the home. Whether the command runs in a session is asked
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
    let (Some(place), Some(note)) = (call.parsed.one("--allow"), call.parsed.one("--note")) else {
        return Err("--allow and --note go together: a place, and what stands there".to_owned());
    };
    if let Some(process) = here.harness {
        return Err(format!(
            "Only the person allows a text, and this command comes from a process of a session: it belongs to the process {process}, which runs that session. If you typed the command in the shell of that session yourself, run it in a terminal that no session started. Nothing was allowed."
        ));
    }
    if file == INPUT || !(here.terminal.answers() && here.terminal.shows()) {
        return Err(
            "a person allows a text, at a terminal and in a file: nothing was allowed".to_owned(),
        );
    }
    let text = File::open(Path::new(&file)).and_then(read);
    let text = text.map_err(|error| format!("{name}: {error}"))?;
    let text = std::str::from_utf8(&text)
        .map_err(|_| format!("{name}: it is no text of UTF-8, so it cannot be searched"))?;
    let asked = allow::Asked {
        name: &name,
        file: Path::new(&file),
        text,
        place: &printable(place),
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
