//! `hive sanitize <file> --allow <line:character> --note <words>`: the person says that what a pattern
//! takes for a secret at that place is none, as a hash or the data of a test.
//!
//! What is kept is an entry in `sanitizer.toml` of the home for each pattern that finds something there, with a print
//! of the text under the key of the home ([`crate::sanitizer::allowed`]), with the time and with the note, and never
//! the text. From then on the text passes `hive sanitize`, wherever it stands. A value of the vault is not allowed this
//! way: the vault finds it, and the person takes it out of the vault where it is no secret any more.
//!
//! **At the doors of Hive an entry holds once the person said yes to it in the inbox** (`crate::sanitizer::consent`),
//! since a session can bring one about, by the command or by the file. The question and the answer say so.
//!
//! **The person says it, at a terminal.** A session that was refused a call must not be able to allow it for
//! itself. So the command is refused below the harness of a session, by the question that `hive open` and
//! the answers of the inbox are asked, before it reads the text or the vault. Elsewhere it asks at the
//! terminal for digits that are drawn for the question, since a text that says yes may lie in a clipboard. That holds
//! up a session that goes on after a refusal, and none that means to get by: a process that cut itself loose from the
//! session can give the command a terminal of its own and type the digits. Nor does it hold the file, which is guarded
//! as every file of the home is, by the rights of the person's account, with which a process of a session runs too.
//!
//! **The question says how wide the yes is**: how long the part is that passes, since a pattern can take a part alone
//! for the secret, as the password of an address, and that it passes in every project, until its entry goes. It asks
//! the person to look at the file once more, since another could have changed it after they looked. The file is read
//! again once they answered, and nothing is allowed where it holds another text than the question was about. A change
//! that was taken back by then is not seen.
//!
//! The entry is added at the end of the file, so that the file stays the person's, with its comments. It is written
//! whole beside its place and moved onto it, for its owner alone, and where a link leads to it onto the place that the
//! link names. A file that does not read, or that changed while the person was asked, is left as it is.

use std::fs::{self, File};
use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use hive_core::clock::{Clock, Entropy};
use hive_core::handle::PatternName;
use hive_registry::file::Memory;
use hive_registry::kinds::sanitizer::{FILE, InForce, NOTE};
use hive_rules::sanitizer::denied::AllowedPath;
use hive_rules::sanitizer::{Finder as _, Masked, mask};
use hive_tui::actions::rules::Line;
use hive_vault::deliver::SHORTEST;
use hive_vault::folder::Files as _;

use super::allow_file::Project;
use super::yes::Yeses;
use crate::cli::answer::show::{Fit, Rows};
use crate::cli::answer::terminal::Terminal;
use crate::cli::out::text::printable;
use crate::cli::steer::rules::ask::{Asking, LEAST, Not};
use crate::cli::steer::rules::{digits_of, laid_out};
use crate::cli::words::Call;
use crate::sanitizer::allowed::AllowKey;
use crate::sanitizer::place::Given;
use crate::sanitizer::{HomeSanitizer, Known, Values, file_of};
use crate::vault::files::HomeFiles;

/// What is allowed, by the words of the command.
pub(super) struct Asked<'a> {
    /// The file, as it is named to the person.
    pub name: &'a str,
    /// Where it is.
    pub file: &'a Path,
    /// Its text, as the question is about it.
    pub text: &'a str,
    /// The place, `12:5`, as it is shown.
    pub place: &'a str,
    /// The note.
    pub note: &'a str,
}

impl<'a> Asked<'a> {
    /// The part of the text `at` these bytes.
    fn part(&self, at: &Range<usize>) -> &'a [u8] {
        &self.text.as_bytes()[at.clone()]
    }
}

/// What the command goes by beside its words.
pub(super) struct Here<'a> {
    /// The terminal of the person.
    pub terminal: &'a dyn Terminal,
    /// The process of the harness below which the command runs, where it runs in the shell of a session.
    pub harness: Option<u32>,
    /// The time of the entry.
    pub clock: &'a dyn Clock,
    /// What the digits and the key are drawn from.
    pub entropy: &'a dyn Entropy,
    /// The project of the home that a word names, or why there is none.
    pub projects: &'a dyn Fn(&str) -> Result<Project, String>,
    /// Whether a session of a project could be given a file where it lies.
    pub place: &'a dyn Fn(&AllowedPath, &Project) -> Given,
    /// What the daemon says of the yeses to the entries that stand, or `None` where none said it.
    pub yeses: Option<&'a Yeses>,
    /// The home that the person has where nothing names another.
    pub default_home: Option<&'a Path>,
}

impl Here<'_> {
    /// What names `home` before the question where it is not the default one, and nothing where it is.
    fn names(&self, home: &Path) -> Vec<Line> {
        if self.default_home == Some(home) {
            return Vec::new();
        }
        vec![
            Line::Says("This goes to the Hive of another home than your default one:".to_owned()),
            Line::Says(printable(&home.to_string_lossy()).into_owned()),
            Line::Gap,
        ]
    }
}

/// When the question about an entry comes to the inbox.
pub(super) const COMES: &str = "The question comes within about a minute where the setting steer is on, and `hive inbox` shows it. Where others wait before it, it comes later, and the log of the daemon says so.";

/// Allows what `asked` names, once the person said so at the terminal, and gives the words for what came of it.
pub(super) fn allow(
    call: &mut Call<'_, '_>,
    asked: &Asked<'_>,
    sanitizer: &HomeSanitizer,
    here: &Here<'_>,
) -> Result<String, String> {
    sanitizer.ready();
    let values = now(sanitizer)?;
    let at = byte_of(asked.text, asked.place).ok_or_else(|| {
        format!(
            "{} is no place in {}: it is a line and a character, as 12:5",
            asked.place, asked.name
        )
    })?;
    let found = found(asked, at, sanitizer, &values)?;
    let note = noted(asked.note, &values)?;
    let holds_it = |(_, at): &(PatternName, Range<usize>)| {
        let part = asked.part(at);
        note.as_bytes().windows(part.len()).any(|one| one == part)
    };
    if found.iter().any(holds_it) {
        return Err(IN_THE_NOTE.to_owned());
    }
    let before = read(&call.home.join(FILE))?;
    asks(call, here, &question(asked, &found))?;
    let (key, had_a_key) = with_the_key(call.home, here)?;
    let (time, note) = (here.clock.now(), serde_json::Value::from(note));
    let entries = found.iter().map(|(pattern, at)| {
        let print = key.print(pattern, asked.part(at));
        // A text in JSON is one of TOML, where it holds no sign of control.
        format!(
            "[[allow]]\npattern = \"{pattern}\"\nprint = \"{print}\"\nat = \"{time}\"\nnote = {note}\n"
        )
    });
    let text = with(&before, &entries.collect::<Vec<_>>());
    // The file is read with the entries before it is written, and the text is searched by it.
    let force = of_text(&text)?;
    let stood = of_text(&before)?.adds.allowed.len();
    if force.adds.allowed.len() < stood + found.len() {
        return Err(format!(
            "nothing was allowed: {FILE} holds as many texts as it may. Take out those that you do not need any more"
        ));
    }
    // The codes are of the entries as the file gives them, which is how the daemon reads them.
    let new = force.adds.allowed.iter().skip(stood);
    let codes: Vec<String> = new.map(|entry| key.code(entry).to_string()).collect();
    sanitizer.adds_and_allows(force);
    if let Some(why) = left(asked, at, &*now(sanitizer)?) {
        return Err(why);
    }
    let stands = File::open(asked.file).and_then(super::read);
    if stands.ok().as_deref() != Some(asked.text.as_bytes()) {
        return Err(format!(
            "nothing was allowed: {} changed while you were asked, so it is another text that you looked at. Look at what stands there now, and run the command again",
            asked.name
        ));
    }
    put(call.home, &before, &text)?;
    let (stands, goes) = if found.len() == 1 {
        ("Its entry stands", "it goes")
    } else {
        ("Its entries stand", "they go")
    };
    let mut said = format!(
        "Allowed. {stands} at the end of {FILE} in the home, and the text is looked for again once {goes} from there."
    );
    said.push_str(&format!(
        " In its sessions and in what it stores Hive holds the text until you say yes to the question about it in the inbox. {COMES}"
    ));
    // It is said here alone: whoever reads another code in the inbox reads of an entry that they did not make.
    said.push_str(&match codes.as_slice() {
        [code] => format!(
            " It opens with the code {code}. Compare all sixteen signs, say yes to that one alone, and no to a question with another code."
        ),
        codes => format!(
            " There is one for each entry, and they open with the codes {}. Compare all sixteen signs of each, say yes to those alone, and no to a question with another code.",
            codes.join(" and ")
        ),
    });
    said.push_str(&anew(had_a_key, &before)?);
    Ok(said)
}

/// What is said where the home had no key, so that one was drawn: what the file allowed `before` was known by the old one.
/// It is empty where there was one, and where nothing was allowed.
pub(super) fn anew(had_a_key: bool, before: &str) -> Result<String, String> {
    let adds = of_text(before)?.adds;
    let stood = adds.allowed.len() + adds.files.len();
    Ok(if had_a_key || stood == 0 {
        String::new()
    } else {
        format!(
            " The key of the home was not there, so a new one was drawn. The {stood} that the file allowed before were known by the old one, and none of them passes any more: take their entries out, and allow the texts and files again where you still need them."
        )
    })
}

/// Why a note does not hold.
const IN_THE_NOTE: &str =
    "the note holds the text itself, or a secret, and it stands in the file as it is";

/// The words of `note`, which stand in the file as they are, so no secret is among them.
pub(super) fn noted<'a>(note: &'a str, values: &Values) -> Result<&'a str, String> {
    let note = note.trim();
    if note.is_empty() || note.len() > NOTE || note.chars().any(char::is_control) {
        return Err(format!(
            "give a note with --note that says what it is, in one line of {NOTE} bytes at the most"
        ));
    }
    match mask(note.as_bytes(), values) {
        Masked::Clean => Ok(note),
        _ => Err(IN_THE_NOTE.to_owned()),
    }
}

/// What is said where the home has no key and none can be made.
fn no_key(why: io::Error) -> String {
    format!(
        "nothing was allowed, since the key by which Hive knows what you allow cannot be read or made: {why}"
    )
}

/// The key of `home`, which is drawn where it has none, and whether it had one.
pub(super) fn with_the_key(home: &Path, here: &Here<'_>) -> Result<(AllowKey, bool), String> {
    let had_a_key = AllowKey::of(home).map_err(no_key)?.is_some();
    let key = AllowKey::made(home, here.entropy).map_err(no_key)?;
    Ok((key, had_a_key))
}

/// The text `before` of the file, with `entries` at its end.
pub(super) fn with(before: &str, entries: &[String]) -> String {
    let mut text = before.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for entry in entries {
        text.push_str(if text.is_empty() { "" } else { "\n" });
        text.push_str(entry);
    }
    text
}

/// Writes `text` into the file of `home`, where that holds `before` still.
pub(super) fn put(home: &Path, before: &str, text: &str) -> Result<(), String> {
    let file = home.join(FILE);
    if read(&file)? != before {
        return Err(format!(
            "nothing was allowed: {FILE} changed while you were asked. Run the command again"
        ));
    }
    let place = fs::canonicalize(&file).unwrap_or(file);
    (HomeFiles.write(&place, text.as_bytes()))
        .map_err(|error| format!("nothing was allowed: {FILE} cannot be written: {error}"))
}

/// What `sanitizer` looks for, where all of it is known: a value of the vault must be known as one before
/// anything is allowed.
pub(super) fn now(sanitizer: &HomeSanitizer) -> Result<Arc<Values>, String> {
    match sanitizer.known() {
        Known::Now(values) => Ok(values),
        Known::Before { why, .. } => Err(format!(
            "nothing can be allowed now, since nobody can say all that is looked for: {}",
            why.0
        )),
    }
}

/// The text of `file`, which is empty where there is none.
pub(super) fn read(file: &Path) -> Result<String, String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!(
            "nothing was allowed: {FILE} cannot be read: {error}"
        )),
    }
}

/// What the file of the home adds where its text is `text`, or that it does not read.
pub(super) fn of_text(text: &str) -> Result<InForce, String> {
    let home = Path::new("home");
    let memory = Memory::new();
    memory.write(&home.join(FILE), text.as_bytes());
    let force = file_of(home, &memory);
    match force.unread {
        None => Ok(force),
        Some(line) => Err(format!(
            "nothing was allowed: {FILE} does not read, at line {line}. `hive check` says why"
        )),
    }
}

/// What the patterns find at the byte `at`, the name of each and the part of the text that it takes for a secret.
fn found(
    asked: &Asked<'_>,
    at: usize,
    sanitizer: &HomeSanitizer,
    values: &Values,
) -> Result<Vec<(PatternName, Range<usize>)>, String> {
    let (name, place) = (asked.name, asked.place);
    let found = values.looked_at(asked.text.as_bytes(), at);
    if found.is_empty() {
        return Err(format!(
            "no pattern finds a secret at {name}:{place}. What the vault guards is not allowed here: take it out of the vault where it is no secret any more"
        ));
    }
    let parts = || found.iter().map(|(_, at)| asked.part(at));
    let known = values.known();
    if parts().any(|part| known.is_some_and(|known| !known.find(part).is_empty())) {
        return Err(format!(
            "at {name}:{place} stands a value of the vault, which is never allowed"
        ));
    }
    if parts().any(|part| part.len() < SHORTEST) {
        let keeps = sanitizer.keeps_a_short_one();
        if keeps.map_err(|why| format!("the vault cannot be read: {}", why.0))? {
            return Err(format!(
                "the text at {name}:{place} is shorter than {SHORTEST} bytes, and the vault keeps a value that is as short. Hive finds no such value in a text, so nobody can say that this is none of them, and a value of the vault is never allowed"
            ));
        }
    }
    Ok(found)
}

/// Why something is found at the byte `at` all the same, or `None` where nothing is.
fn left(asked: &Asked<'_>, at: usize, values: &Values) -> Option<String> {
    let is_left = match mask(asked.text.as_bytes(), values) {
        Masked::Clean => false,
        Masked::Held(_) => true,
        Masked::Rewritten(rewritten) => {
            let mut places = rewritten.places().iter();
            places.any(|place| place.was.contains(&at))
        }
    };
    // A text with escapes is searched as its reader reads it, which is another one than its bytes.
    let why = if asked.text.contains(['\\', '%', '&']) {
        "the text can be written with escapes there. Put it into a file as it reads, and allow it there"
    } else {
        "another secret reaches over the place. Allow the text where it stands by itself"
    };
    is_left.then(|| {
        format!(
            "nothing was allowed, since something would be found at {}:{} all the same: {why}",
            asked.name, asked.place
        )
    })
}

/// What the person is asked: the part of the text that each pattern takes for a secret, and how wide a yes is.
fn question(asked: &Asked<'_>, found: &[(PatternName, Range<usize>)]) -> Vec<Line> {
    let mut lines = vec![
        Line::Says(format!(
            "You are about to say that this is no secret, though a pattern takes it for one, in {}:",
            asked.name
        )),
        Line::Gap,
    ];
    for (pattern, at) in found {
        let signs = String::from_utf8_lossy(asked.part(at)).chars().count();
        let from = place_of(asked.text, at.start);
        let said = format!("the {signs} characters from {from} on, which look like `{pattern}`");
        lines.push(Line::Says(said));
    }
    lines.push(Line::Gap);
    let wide = format!(
        "It is these characters alone, and nothing that stands beside them, as the user and the host of an address with a password. They pass from now on in every project, wherever they stand, until you take the entry out of {FILE}. `hive sanitize` lets them pass at once. In its sessions and in what it stores Hive holds them until you say yes once more, to the question about this entry in the inbox."
    );
    lines.push(Line::Says(wide));
    lines.push(Line::Gap);
    lines.push(Line::Says(format!(
        "Look at {} once more before you answer, since a session could have changed it after you looked.",
        asked.name
    )));
    lines
}

/// Shows `lines` and asks for the digits that are drawn for them. Where the home has a key that does not read, no digits help, so
/// nobody is asked for them.
pub(super) fn asks(call: &mut Call<'_, '_>, here: &Here<'_>, lines: &[Line]) -> Result<(), String> {
    AllowKey::of(call.home).map_err(no_key)?;
    let size = here.terminal.size();
    let size = size.filter(|size| size.columns >= LEAST.columns && size.rows >= LEAST.rows);
    let size = size.ok_or("nothing was allowed: this terminal does not say how large it is, or is too small for the question. Run the command in a larger one")?;
    let drawn = here.entropy.draw().map_err(|_| {
        "nothing was allowed: the system gives no random digits for the question".to_owned()
    })?;
    let mut all = here.names(call.home);
    all.extend_from_slice(lines);
    let text = laid_out(&all, Fit::of(Rows::All, Some(size.columns)));
    let mut asking = Asking {
        errors: &mut *call.errors,
        input: &mut *call.input,
        terminal: here.terminal,
    };
    let asked = asking.confirms(&text, "", &digits_of(drawn), size.columns);
    asked.map_err(|not| {
        let why = match not {
            Not::Shown => "the question could not be shown",
            Not::Dropped => {
                "this terminal does not drop what was typed before the question. Run the command in a terminal of your own"
            }
            Not::ReadOn => "the question was not read to its end",
            Not::Digits => "the digits of the question were not typed",
            Not::Size => "the terminal changed its size. Run the command again",
        };
        format!("nothing was allowed: {why}")
    })
}

/// The byte of `text` at `place`, a line and a character in it, each from 1.
fn byte_of(text: &str, place: &str) -> Option<usize> {
    let (line, sign) = place.split_once(':')?;
    let (line, sign) = (line.parse::<usize>().ok()?, sign.parse::<usize>().ok()?);
    let mut lines = text.split_inclusive('\n');
    let before: usize = lines
        .by_ref()
        .take(line.checked_sub(1)?)
        .map(str::len)
        .sum();
    let (within, _) = lines.next()?.char_indices().nth(sign.checked_sub(1)?)?;
    Some(before + within)
}

/// The line and the character of the byte `at` of `text`, as [`byte_of`] reads them.
fn place_of(text: &str, at: usize) -> String {
    let before = String::from_utf8_lossy(&text.as_bytes()[..at]);
    let line = before.rsplit('\n').next().unwrap_or_default();
    format!(
        "{}:{}",
        before.matches('\n').count() + 1,
        line.chars().count() + 1
    )
}

#[cfg(test)]
pub(super) mod tests;
