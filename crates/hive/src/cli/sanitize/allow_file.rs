//! `hive sanitize <file> --allow-file --project <project> --note <words>`: the person lets the sessions of one project
//! read one file that a rule of the sanitizer keeps from every session, as the settings of the tests of the project.
//!
//! What is kept is an entry in `sanitizer.toml` of the home with the whole path of the file, the id of the project, the
//! time and the note. As with a text ([`super::allow`]) the entry alone gives no session anything: the person says yes to
//! it once more in the inbox, by its code (`crate::sanitizer::consent`). The person says it at a terminal, by digits that
//! are drawn for the question, and the command is refused below the harness of a session.
//!
//! **The entry is of one path and one project.** The path is the one to which the system leads the word of the command,
//! through every link, and the question shows it whole. The project is one that the daemon of the home knows, and the
//! question names its path and its id.
//!
//! **An entry that would open nothing is not written.** So the command asks before the question what the door asks later:
//! whether the file is a plain one with one name ([`is_itself`]), whether the person can allow it at all
//! (`Denied::can_be_allowed`), whether a session of the project could be given it where it lies
//! (`crate::sanitizer::place`), and whether the inbox would show the path, since a secret in it is masked. Where nobody can
//! say the third for sure, the question says so.
//! The daemon has to know such an entry too: one of before closes its sanitizer over it. So the daemon is asked before the
//! question, and once more right before the entry is written.
//!
//! **What stands in the file is no part of the entry.** The question says so, and how many secrets Hive finds there now.
//! What Hive finds in it when a session reads it is masked, as in every result.

use std::fs::{self, File};
use std::path::Path;

use hive_core::id::ProjectId;
use hive_registry::kinds::sanitizer::{AllowedFile, FILE, FILES};
use hive_rules::sanitizer::denied::AllowedPath;
use hive_rules::sanitizer::rules::Unsearched;
use hive_rules::sanitizer::{Masked, mask};
use hive_tui::actions::rules::Line;
use serde_json::Value;

use super::allow::{COMES, Here, anew, asks, noted, now, of_text, put, read, with, with_the_key};
use super::yes::Became;
use crate::cli::out::text::printable;
use crate::cli::words::Call;
use crate::daemon::inbox::Words;
use crate::sanitizer::consent::{Entry, named};
use crate::sanitizer::place::Given;
use crate::sanitizer::stands::is_itself;
use crate::sanitizer::{HomeSanitizer, Values};

/// What is allowed, by the words of the command.
pub(super) struct Asked<'a> {
    /// The file, as the person wrote it.
    pub file: &'a str,
    /// The project, by its path in the tree or by its id.
    pub project: &'a str,
    /// The note.
    pub note: &'a str,
}

/// A project of the home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Project {
    /// Its id, which the entry holds.
    pub id: ProjectId,
    /// Its path in the tree, by which the person knows it.
    pub path: String,
}

/// Allows the file that `asked` names, once the person said so at the terminal, and gives the words for what came of it.
pub(super) fn allow(
    call: &mut Call<'_, '_>,
    asked: &Asked<'_>,
    sanitizer: &HomeSanitizer,
    here: &Here<'_>,
) -> Result<String, String> {
    sanitizer.ready();
    let values = now(sanitizer)?;
    let path = path_of(asked.file)?;
    if !Words::of(sanitizer, path.as_str()).shows(path.as_str()) {
        return Err("nothing was allowed: a part of the whole path of this file is a secret to Hive, so the question about it would never come to the inbox, and the path would stand in the file of the home as it is".to_owned());
    }
    let holds = held(&path, &values)?;
    let note = noted(asked.note, &values)?;
    let project = (here.projects)(asked.project)?;
    // The door asks the same of the entry, so that a yes to it would open nothing.
    if !sanitizer
        .denied_in(Some(project.id))
        .can_be_allowed(path.as_str())
    {
        return Err(format!(
            "nobody can allow {}: it lies in the home of Hive, or a path under [deny] in {FILE} keeps it from every session",
            path.as_str()
        ));
    }
    let before = read(&call.home.join(FILE))?;
    let is_it = |of: &&AllowedFile| of.path == path && of.project == project.id;
    if let Some(one) = of_text(&before)?.adds.files.iter().find(is_it) {
        let became = match here.yeses {
            // Whatever the log says of it, nothing that is allowed passes without the key.
            _ if sanitizer.lifts_nothing().is_some() => Became::Keyless,
            Some(yeses) => yeses.of(&Entry::from(one.clone())),
            None => Became::Unsaid,
        };
        return Err(stands(one.line, became));
    }
    let place = (here.place)(&path, &project);
    if let Some(why) = nowhere(&place, &path, &project) {
        return Err(why);
    }
    let is_sure = place == Given::There;
    asks(call, here, &question(&path, &project, holds, is_sure))?;
    // Another program can have started another daemon while the person was asked, one of before among them.
    if (here.projects)(asked.project)?.id != project.id {
        return Err(format!(
            "nothing was allowed: `{}` is another project than when you were asked. Run the command again",
            printable(asked.project)
        ));
    }
    let (key, had_a_key) = with_the_key(call.home, here)?;
    // A text in JSON is one of TOML, where it holds no sign of control.
    let (whole, note) = (Value::from(path.as_str()), Value::from(note));
    let entry = format!(
        "[[allow_file]]\npath = {whole}\nproject = \"{}\"\nat = \"{}\"\nnote = {note}\n",
        project.id,
        here.clock.now(),
    );
    let text = with(&before, &[entry]);
    let force = of_text(&text)?;
    // The code is of the entry as the file gives it, which is how the daemon reads it.
    let entry = force.adds.files.iter().find(is_it).ok_or_else(|| {
        format!(
            "nothing was allowed: {FILE} holds as many files as it may, which are {FILES}. Take out those that you do not need any more"
        )
    })?;
    let code = key.code(entry);
    if path_of(asked.file).as_ref() != Ok(&path) {
        return Err(format!(
            "nothing was allowed: {} is another file than when you were asked. Look at what stands there now, and run the command again",
            printable(asked.file)
        ));
    }
    put(call.home, &before, &text)?;
    let anew = anew(had_a_key, &before)?;
    Ok(format!(
        "Allowed. Its entry stands at the end of {FILE} in the home, and the file is refused again once it goes from there. No session is given the file until you say yes to the question about it in the inbox. {COMES} It opens with the code {code}. Compare all sixteen signs, say yes to that one alone, and no to a question with another code.{anew}"
    ))
}

/// What is said of an entry for the file and the project that stands at `line` already, of whose question that `became`. The
/// person is sent to a yes by the code that this command showed them alone, since another program can have written the
/// entry.
fn stands(line: u32, became: Became) -> String {
    let anew = "take the entry out and allow the file again";
    let by_the_code = format!(
        "Say yes there to a question alone that opens with the code which this command showed you when you allowed the file. Where you have no such code, another program can have written the entry: {anew}"
    );
    let says = match became {
        Became::Yes => "You said yes to it in the inbox, and that holds".to_owned(),
        Became::No => format!(
            "Its question in the inbox was answered without a yes of yours, so no session is given the file. Where you want it after all, {anew}"
        ),
        Became::Waits => format!("It waits for you in the inbox. {by_the_code}"),
        Became::Unasked => format!("You were not asked about it in the inbox yet. {by_the_code}"),
        Became::Off => format!(
            "Nobody can ask you about it in the inbox while the setting steer is off. {by_the_code}"
        ),
        Became::ForNone => {
            "It is for the project of the sessions that are in none, so no yes opens it: take it out".to_owned()
        }
        Became::Keyless => format!(
            "No session is given the file now, whatever you said in the inbox, since the key of the home cannot be read. Put the key back as it was. Where you cannot, take it out of the home if it stands there, {anew}"
        ),
        Became::Unsaid | Became::Refused => {
            format!("Nobody can say now whether you said yes to it in the inbox. {by_the_code}")
        }
    };
    format!(
        "nothing was allowed: {FILE} has an entry for this file and project already, at line {line}. {says}"
    )
}

/// Why no session of `project` could be given the file at `path` where it lies, or `None` where one could, or where nobody
/// can say it.
fn nowhere(place: &Given, path: &AllowedPath, project: &Project) -> Option<String> {
    let named = printable(&project.path);
    let why = match place {
        Given::There | Given::Unsaid => return None,
        Given::OfAnother(other) => format!(
            "lies in a folder of the project `{}`, so no session of `{named}` could be given it. Name the project of the folder, or the file in a checkout of `{named}`",
            printable(other)
        ),
        Given::OfNone => format!(
            "lies in a folder of no project, so no session of `{named}` could be given it. A folder is of a project by a file `.hive/project.toml` in it or above it, or by a [[workspace]] in a project file of your home"
        ),
        Given::Away { folder, then } => {
            let why = nowhere(then, path, project)?;
            return Some(format!(
                "{why}. A folder that is listed for `{named}` is not there or gives no answer, so nobody could look from it: {}",
                printable(folder)
            ));
        }
        Given::CutOff => format!(
            "lies in a folder of `{named}`, and no session of it could be given the file all the same: the top of another checkout or of another project stands between the file and the checkout in which such a session is started, or the project stands below the top of its checkout"
        ),
    };
    Some(format!("nothing was allowed: {} {why}", path.as_str()))
}

/// The whole path of the file to which the system leads `file`, where a session can be given it.
fn path_of(file: &str) -> Result<AllowedPath, String> {
    let name = printable(file);
    let led =
        fs::canonicalize(file).map_err(|error| format!("nothing was allowed: {name}: {error}"))?;
    let whole = led
        .to_str()
        .ok_or_else(|| format!("{name}: its path is no text of Unicode"))?;
    // Windows writes a path that it led through with this before its drive.
    let whole = whole.strip_prefix(r"\\?\").unwrap_or(whole);
    let path = whole.parse::<AllowedPath>().map_err(|why| {
        format!(
            "nobody can allow {}, to which {name} leads: {why}",
            printable(whole)
        )
    })?;
    match is_itself(Path::new(whole)) {
        Ok(true) => Ok(path),
        Ok(false) => Err(format!(
            "{} is no plain file with one name: it is a folder or a device, or a hard link gives it another name, under which it can be changed. No session is given such a file",
            printable(whole)
        )),
        Err(error) => Err(format!("nothing was allowed: {name}: {error}")),
    }
}

/// How many secrets the sanitizer finds in the file now.
fn held(path: &AllowedPath, values: &Values) -> Result<usize, String> {
    let name = path.as_str();
    let text = File::open(name).and_then(super::read);
    let text = text.map_err(|error| format!("nothing was allowed: {name}: {error}"))?;
    if std::str::from_utf8(&text).is_err() {
        return Err(format!(
            "nothing was allowed: {name}: it is no text of UTF-8, so nobody can search what a session would read"
        ));
    }
    match mask(&text, values) {
        Masked::Clean => Ok(0),
        Masked::Rewritten(rewritten) => Ok(rewritten.places().len()),
        Masked::Held(held) => Err(format!(
            "nothing was allowed: {name}: it {}",
            Unsearched::from(held.why()).words()
        )),
    }
}

/// What the person is asked: the file, whole, the project, how wide a yes is, and what Hive finds in the file now. Where it
/// is not `is_sure` that a session of the project can be given the file where it lies, that is said.
fn question(path: &AllowedPath, project: &Project, holds: usize, is_sure: bool) -> Vec<Line> {
    let says = |text: String| [Line::Says(text), Line::Gap];
    let found = match holds {
        0 => "It finds none there now, which does not say that there is none.".to_owned(),
        1 => "It finds one there now.".to_owned(),
        _ => format!("It finds {holds} there now."),
    };
    let lines = [
        says(format!(
            "You are about to let the sessions of a project read a file that the rule `{}` keeps from every session:",
            path.rule()
        )),
        says(named(path)),
        says(format!(
            "The project has the id {}, which the question in the inbox names too, and says of itself that it is `{}`.",
            project.id,
            printable(&project.path)
        )),
        says(format!(
            "It is this one file, at this path, and no other of its name, also none in another checkout or worktree. A session of the project is given it where it was started in the checkout in which the file lies, or, where that is in no checkout, in the folder of the file or above it. The tools of its harness that read a file and that search in one give it, and no command does. It holds whatever stands in the file later, until you take the entry out of {FILE}."
        )),
        says(format!(
            "Hive masks the secrets that it finds in what the session reads. {found} One that Hive does not know goes to the model as it stands, so look at the file once more before you answer."
        )),
        says(
            "No session is given the file until you say yes once more, to the question about this entry in the inbox."
                .to_owned(),
        ),
    ];
    let mut lines: Vec<Line> = lines.into_iter().flatten().collect();
    if !is_sure {
        lines.extend(says(
            "Nobody can say for sure now that a session of this project is given the file where it lies: a project file does not load, or the folder gives no answer. `hive check` names such a file.".to_owned(),
        ));
    }
    lines.pop();
    lines
}

#[cfg(test)]
mod tests;
