//! The archive of handoffs: `<project>/<YYYY-MM-DD>-<HHMM>-<slug>.md`, one Markdown file for each,
//! and in a folder below a project those that a program made, whose names end in `-<8 hex>`.
//!
//! The files have no front matter. The project is the name of its folder, which is the name of no
//! checkout. The name of a file states a time and no zone. A text names its session in words, if at
//! all, so a document is of a session only where its text says so of exactly one ([`ties`]).

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use hive_rules::sanitizer::Finder;

use super::super::handle::{Handle, Hint, Kind};
use super::{Archive, Reading, SessionName, Ties, What, Written};

/// Reads the archive in the folder `root`. None of `homes` is one ([`super::homes`]).
pub fn read(root: &Path, homes: &[PathBuf], finder: &dyn Finder) -> io::Result<Archive> {
    let mut reading = Reading::new(homes, finder);
    let root = reading.root(root)?;
    for (project, hint) in reading.names(&root, &[]) {
        if let Some(folder) = reading.opens(&root, &[&project], hint, Kind::Folder) {
            under(&mut reading, &folder, &[&project]);
        }
    }
    Ok(reading.done())
}

/// Reads the files of a folder at `at`, and those of the folders in the folder of a project.
fn under(reading: &mut Reading<'_>, folder: &Handle, at: &[&str]) {
    for (name, hint) in reading.names(folder, at) {
        let place: Vec<&str> = at.iter().copied().chain([name.as_str()]).collect();
        match named(&name) {
            Some((written, made)) if hint != Hint::Folder => {
                let what = if made && at.len() > 1 {
                    What::Pack
                } else {
                    What::Handoff
                };
                if let Some(file) = reading.opens(folder, &place, hint, Kind::File) {
                    reading.document(&file, &place, what, written, ties);
                }
            }
            _ if at.len() == 1 => {
                if let Some(folder) = reading.opens(folder, &place, hint, Kind::Folder) {
                    under(reading, &folder, &place);
                }
            }
            _ => reading.leaves(&place),
        }
    }
}

/// The time that the name of a file states, and whether the name ends as that of a program does.
/// `None` where it is no name of a handoff.
fn named(name: &str) -> Option<(Written, bool)> {
    let stem = name.strip_suffix(".md")?;
    let (stamp, slug) = (stem.get(..15)?, stem.get(15..)?);
    let shape = stamp.bytes().enumerate().all(|(at, byte)| match at {
        4 | 7 | 10 => byte == b'-',
        _ => byte.is_ascii_digit(),
    });
    let slug = slug.strip_prefix('-').filter(|slug| !slug.is_empty())?;
    let number = |from: usize, to: usize| stamp.get(from..to)?.parse::<u32>().ok();
    let year = number(0, 4)?;
    let leaps = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match number(5, 7)? {
        2 if leaps => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    let fits = shape
        && (1..=days).contains(&number(8, 10)?)
        && number(11, 13)? < 24
        && number(13, 15)? < 60;
    let made = slug.rsplit('-').next().is_some_and(|last| {
        last.len() == 8
            && last
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    });
    fits.then(|| {
        let written = format!("{} {}:{}", &stamp[..10], &stamp[11..13], &stamp[13..]);
        (Written::NoZone(written), made)
    })
}

/// The sessions that a text ties itself to. It is of the one that it names as "Session" at the start of a
/// line or after a full stop, with a capital and the id after it, which may stand between backticks,
/// where it names no other in any way but the earlier one: that is the one that it says it goes on
/// "from". A word before the name can say anything of it, as in "Previous Session", so such a session is
/// only mentioned: it ties nothing, and where a text names two of a kind neither is known. What the line
/// or the heading before says of a session is not read.
pub(super) fn ties(text: &str) -> Ties {
    let (mut own, mut earlier, mut mentioned) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for word in ["Session", "session"] {
        for (at, _) in text.match_indices(word) {
            let before = &text[..at];
            if before.ends_with(char::is_alphanumeric) {
                continue;
            }
            let after = text[at + word.len()..].trim_start_matches([' ', ':', '`']);
            let id = after.get(..36).and_then(SessionName::of).filter(|_| {
                !after[36..].starts_with(|next: char| next.is_ascii_alphanumeric() || next == '-')
            });
            let is_earlier = before
                .split_whitespace()
                .next_back()
                .is_some_and(|word| word.trim_end_matches(':').eq_ignore_ascii_case("from"));
            // The marks of a list, of a quote and of a stress say nothing.
            let start = before.trim_end_matches([' ', '\t', '-', '*', '_', '>', '#']);
            let begins = start.is_empty() || start.ends_with(['\n', '.']);
            let of = if is_earlier {
                &mut earlier
            } else if word == "Session" && begins {
                &mut own
            } else {
                &mut mentioned
            };
            of.extend(id);
        }
    }
    let one = |of: &BTreeSet<SessionName>| of.first().copied().filter(|_| of.len() == 1);
    let own = one(&own).filter(|own| mentioned.iter().all(|other| other == own));
    Ties {
        own,
        earlier: one(&earlier).filter(|earlier| Some(*earlier) != own),
    }
}
