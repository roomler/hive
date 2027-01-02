//! `hive proposals look [<folder>...]`: runs the finders of the optimizer over the instruction files of
//! the repositories that hold the folders named, or the current one, and over the person's own file, and
//! tells every fault with what to look at.
//!
//! It writes nothing, asks no daemon and starts no program but git, which runs nothing that a repository
//! names (`hive_analyse::optimizer::git`). It proposes nothing either: it says which faults a proposal
//! could mend, and the pass that records proposals makes those.
//!
//! What it reads stands in `daemon/proposals.rs`. Where the sanitizer of the home is closed, no file is
//! read, and the command says so.
//!
//! What every session is given and none uses is counted from the log, which this command does not read.
//! It says so, and `hive check` says what is wrong with a project file. Where the ids of the home do not read,
//! nobody can say which repositories the home lists, and the command says that too.
//!
//! Where no folder is named and the current one lies in no repository with a project of Hive, it looks through
//! the person's own file alone and says why.
//!
//! The code is 0 where it looked, whatever it found, 1 where something was not read, the repository of the
//! current folder among it, and 2 where the words are wrong or a folder named is wrong.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use hive_analyse::optimizer::find;
use hive_analyse::optimizer::git::Git;
use hive_analyse::proposals::plan::plan;
use hive_analyse::proposals::words;
use hive_claude::launch::env::CONFIG_DIR;
use hive_core::id::ProjectId;
use hive_registry::file::{Disk, Files, Standing, repository_of};
use hive_registry::problem::printable;

use crate::cli::words::Streams;
use crate::daemon::defined::OfFiles;
use crate::daemon::ids::read_ids;
use crate::daemon::proposals::{Around, Given, Looked, key_of, listed_by_the_home};
use crate::daemon::sources::SystemClock;
use crate::sanitizer::HomeSanitizer;

#[cfg(test)]
mod tests;

/// What the command prints where it does not know its words.
pub const USAGE: &str = "usage: hive proposals look [<folder>...]\n";

/// Runs the command in the home `home`.
pub fn command(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    let person = std::env::home_dir();
    let harness = std::env::var_os(CONFIG_DIR)
        .map(PathBuf::from)
        .or_else(|| person.as_ref().map(|person| person.join(".claude")));
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.ready();
    let around = Around {
        home,
        harness: harness.as_deref(),
        sanitizer: &sanitizer,
        git: &|folder| Git::new(folder),
    };
    let here = std::env::current_dir().ok();
    let listed = listed_in(home, person.as_deref());
    let from = Places {
        person: person.as_deref(),
        here: here.as_deref(),
        listed: listed.as_ref().map_err(ToString::to_string),
    };
    look(&around, &from, words, streams.output, streams.errors)
}

/// From where the folders named are looked for.
struct Places<'a> {
    /// The person's folder, which is no repository of theirs.
    person: Option<&'a Path>,
    /// The current folder.
    here: Option<&'a Path>,
    /// The repositories that the project files of the home list, each by the key of its root, or why nobody can
    /// say which they are.
    listed: Result<&'a BTreeMap<String, ProjectId>, String>,
}

/// The repositories that the home lists. A home in which no daemon ever ran has no ids, and lists none here.
fn listed_in(home: &Path, person: Option<&Path>) -> io::Result<BTreeMap<String, ProjectId>> {
    let Some(ids) = read_ids(home)? else {
        return Ok(BTreeMap::new());
    };
    let files = OfFiles::read(home, ids, &Disk, person.map(Path::to_path_buf));
    let listed = listed_by_the_home(&files).into_iter();
    let listed =
        listed.filter_map(|one| Some((key_of(Path::new(one.folder.as_str()))?, one.project)));
    Ok(listed.collect())
}

fn look(
    around: &Around<'_>,
    from: &Places<'_>,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    if words
        .iter()
        .any(|word| word.is_empty() || word.starts_with('-'))
    {
        let _ = errors.write_all(USAGE.as_bytes());
        return ExitCode::from(2);
    }
    if let Err(why) = &from.listed {
        let _ = writeln!(errors, "hive proposals look: {why}");
    }
    let (checkouts, left_out) = match checkouts(around.home, from, words) {
        Ok(chosen) => chosen,
        Err(wrong) => {
            for line in wrong {
                let _ = writeln!(errors, "hive proposals look: {line}");
            }
            return ExitCode::from(2);
        }
    };
    let read = Looked::of(around, &checkouts);
    let _ = output.write_all(told(&read).as_bytes());
    for not in left_out.iter().chain(&read.not) {
        let _ = writeln!(errors, "hive proposals look: {not}");
    }
    if left_out.is_none() && read.not.is_empty() && from.listed.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The checkouts that hold the folders named, each once, or the one of the current folder where none is
/// named. Where that one lies in none, there is no checkout, and the second of the two says why.
fn checkouts(
    home: &Path,
    from: &Places<'_>,
    words: &[&str],
) -> Result<(Vec<Given>, Option<String>), Vec<String>> {
    let of = |folder: &Path| -> Result<Given, &'static str> {
        let canonical = Disk.canonical(folder).ok();
        let canonical = canonical
            .filter(|at| matches!(Disk.standing(at), Ok(Standing::Folder)))
            .ok_or("is no folder")?;
        let own = repository_of(&Disk, &canonical, home, from.person);
        let listed = canonical.ancestors().find_map(|above| {
            let project = from.listed.as_ref().ok()?.get(&key_of(above)?)?;
            Some((above.to_owned(), Some(*project)))
        });
        match (own, listed) {
            // The nearer of two, and of one that both name the word of the home.
            (Some(own), Some((at, _))) if own != at && own.starts_with(&at) => Ok((own, None)),
            (_, Some(listed)) => Ok(listed),
            (Some(own), None) => Ok((own, None)),
            (None, None) if from.listed.is_err() => Err(
                "lies in no repository with a file of Hive: no folder above it holds `.hive/project.toml`, and nobody can say now which ones the project files of the home list",
            ),
            (None, None) => Err(
                "lies in no repository with a project of Hive: no folder above it holds `.hive/project.toml`, and no project file of the home lists one",
            ),
        }
    };
    if words.is_empty() {
        return Ok(match from.here.map_or(Err("is not known"), of) {
            Ok(here) => (vec![here], None),
            Err(why) => (
                Vec::new(),
                Some(format!(
                    "no repository was looked through: the current folder {why}."
                )),
            ),
        });
    }
    let (mut found, mut wrong) = (Vec::new(), Vec::new());
    for word in words {
        let folder = match from.here {
            Some(here) => here.join(word),
            None => PathBuf::from(word),
        };
        match of(&folder) {
            Ok(checkout) if found.contains(&checkout) => {}
            Ok(checkout) => found.push(checkout),
            Err(why) => wrong.push(format!("{} {why}", printable(word))),
        }
    }
    if wrong.is_empty() {
        Ok((found, None))
    } else {
        Err(wrong)
    }
}

/// What was found, in words.
fn told(read: &Looked) -> String {
    let opening = &read.opening();
    let faults = find(opening);
    let planned = plan(opening, &faults);
    let files = match opening.layers.len() {
        1 => "1 instruction file".to_owned(),
        many => format!("{many} instruction files"),
    };
    let mut said = match faults.len() {
        0 => format!("Looked through {files} and found nothing.\n"),
        1 => format!("Looked through {files} and found 1 thing to look at.\n"),
        many => format!("Looked through {files} and found {many} things to look at.\n"),
    };
    for (at, fault) in faults.iter().enumerate() {
        let words = words::fault(opening, fault);
        said.push_str(&format!(
            "\n{}. [{}] {}\n",
            at + 1,
            fault.kind.name(),
            printable(&words)
        ));
        if planned.iter().any(|one| one.faults.contains(&at)) {
            let both_ends = fault.place.as_ref();
            let both_ends = both_ends.is_some_and(|place| read.has_both_ends(place.layer));
            said.push_str(if both_ends {
                "   Hive proposes no change for it while some lines of the file end in CR LF and others in LF.\n"
            } else {
                "   Hive can propose a change for it.\n"
            });
        }
    }
    said.push('\n');
    if read.was_cut_short() {
        said.push_str(
            "Git was asked too much or was too slow, so more may be stale than is told here.\n",
        );
    }
    said.push_str(
        "Nothing was written. Skills and servers that no session uses are not looked for here.\n",
    );
    said
}
