//! `hive import archive <kind> <dir>`: what the import of an archive would take, without taking it.
//!
//! It reads the archive as the import does, through the sanitizer of the home, and prints counts,
//! and the place of each file that is kept out with why. It prints no word of a document and
//! writes nothing. It ends with 0 where the archive reads, and with 1 where a file or a folder in it did
//! not open or read, which it names, or where the sanitizer is closed, since a text that nobody searched
//! is not read. It ends with 2 where the folder itself does not read,
//! and where it is a home folder or that of a harness.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use hive_rules::sanitizer::Finder;

use super::{Archive, How, coordinator, handoffs, registry};
use crate::cli::out::text::printable;
use crate::daemon::sources::SystemClock;
use crate::sanitizer::HomeSanitizer;

/// The kinds of archive, as the command line names them.
pub const KINDS: [&str; 3] = ["handoffs", "coordinator", "registry"];

/// Reads the archive of a kind of [`KINDS`]; `None` for another word.
fn read(
    kind: &str,
    folder: &Path,
    homes: &[PathBuf],
    finder: &dyn Finder,
) -> Option<io::Result<Archive>> {
    Some(match kind {
        "handoffs" => handoffs::read(folder, homes, finder),
        "coordinator" => coordinator::read(folder, homes, finder),
        "registry" => registry::read(folder, homes, finder),
        _ => return None,
    })
}

/// Runs the command, in the home `home`. None of `homes` is an archive ([`super::homes`]).
pub fn run(
    home: &Path,
    homes: &[PathBuf],
    kind: &str,
    folder: &Path,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.ready();
    let values = match sanitizer.values() {
        Ok(values) => values,
        Err(why) => {
            let _ = writeln!(
                errors,
                "the sanitizer is closed, so nothing is read: {}",
                why.0
            );
            return ExitCode::FAILURE;
        }
    };
    match read(kind, folder, homes, &*values) {
        Some(Ok(archive)) => {
            let _ = output.write_all(said(&archive).as_bytes());
            let unread = archive.kept_out.iter().filter(|one| one.why.is_unread());
            match unread.count() {
                0 => ExitCode::SUCCESS,
                count => {
                    let _ = writeln!(
                        errors,
                        "{count} of the files and folders did not open or read, so this is not the whole archive"
                    );
                    ExitCode::FAILURE
                }
            }
        }
        Some(Err(error)) => {
            let _ = writeln!(errors, "{}: {error}", folder.display());
            ExitCode::from(2)
        }
        None => {
            let _ = writeln!(errors, "{kind} is no archive: {}", KINDS.join(", "));
            ExitCode::from(2)
        }
    }
}

/// What the command prints of an archive.
pub(super) fn said(archive: &Archive) -> String {
    let mut text = String::new();
    let tied = archive
        .documents
        .iter()
        .filter(|document| document.ties.own.is_some())
        .count();
    let _ = writeln!(
        text,
        "documents: {}, of a session: {tied}, of none that is known: {}",
        archive.documents.len(),
        archive.documents.len() - tied
    );
    let mut kinds: BTreeMap<&str, u64> = BTreeMap::new();
    for document in &archive.documents {
        *kinds.entry(document.what.name()).or_default() += 1;
    }
    for (kind, count) in kinds {
        let _ = writeln!(text, "  {kind}: {count}");
    }
    let earlier = archive.documents.iter();
    let earlier = earlier.filter(|document| document.ties.earlier.is_some());
    let _ = writeln!(
        text,
        "documents that go on from an earlier session: {}",
        earlier.count()
    );
    let lineage = |how: How| archive.lineage.iter().filter(|one| one.how == how).count();
    let _ = writeln!(
        text,
        "sessions that went on from another: {}, resumed: {}, the next generation: {}, unsaid: {}",
        archive.lineage.len(),
        lineage(How::Resumed),
        lineage(How::Generation),
        lineage(How::Unknown)
    );
    let _ = writeln!(
        text,
        "entries of a registry and states of a coordinator that read: {}",
        archive.entries
    );
    let _ = writeln!(
        text,
        "files of no form that is known, left alone: {}",
        archive.others
    );
    for place in &archive.other_places {
        let _ = writeln!(text, "  {}", printable(&place.reported()));
    }
    let more = archive.others - archive.other_places.len() as u64;
    if more > 0 && !archive.other_places.is_empty() {
        let _ = writeln!(text, "  and {more} more");
    }
    if archive.is_of_no_form() {
        text.push_str("No file has the form of this archive: is it the folder of another kind?\n");
    }
    let _ = writeln!(text, "kept out: {}", archive.kept_out.len());
    for one in &archive.kept_out {
        let place = one.place.as_ref().map_or_else(
            || "the archive".to_owned(),
            |place| printable(&place.reported()).into_owned(),
        );
        let _ = writeln!(text, "  {place}: {}", one.why);
    }
    text.push_str("Nothing was written: this shows what an import would take.\n");
    text
}
