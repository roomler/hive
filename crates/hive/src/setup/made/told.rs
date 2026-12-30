//! What a file of the list holds, where nothing proves that its folder is a home of Hive.
//!
//! A person who deletes the home by hand while a harness still has Hive's hooks finds it there again:
//! the next hook makes it anew, with the spool in it and no ids. The status line, `hive import
//! transcripts` and a daemon that ran on do the same, and so does a first start or a first setup that
//! is killed before its proof stands. None of that is a person's, and a name does not say so, so each
//! file that can come about in such a way is told by its bytes.
//!
//! A kill cuts a file anywhere. So an empty file is Hive's, which holds nothing to lose, and so is one
//! whose bytes are the beginning of what Hive writes there.
//!
//! A power cut can leave a file its length and none of its bytes, which then read as zeros. The daemon
//! finds no input and no count in such a file of the spool, and keeps nothing of it. So a file of zeros
//! alone is Hive's in the spool, and holds nothing to lose ([`zeros`]).

use std::fs::{self, File};
use std::io::Read as _;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::cli::hook::Dropped;
use crate::daemon::spool::MARK;
use crate::daemon::stamp::Stamp;
use crate::setup::guard;

/// Whether bytes are what Hive writes into a file, or the beginning of it.
/// It gets the path of the file as well.
pub(super) type Told = fn(&Path, &[u8]) -> bool;

/// The most bytes of a file that are read. What is longer reads as cut there.
const READ_MOST: u64 = 16 * 1024 * 1024;

/// Whether the file at `path` is told so. A link is not: a person made it.
pub(super) fn holds(path: &Path, told: Told) -> bool {
    let Ok(entry) = fs::symlink_metadata(path) else {
        return false;
    };
    if !entry.is_file() || entry.len() == 0 {
        return entry.is_file();
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(READ_MOST).read_to_end(&mut bytes))
        .is_ok()
        && told(path, &bytes)
}

/// Whether a file holds zeros alone, as a power cut leaves it. One of which only the beginning was read
/// may hold more behind it.
fn zeros(bytes: &[u8]) -> bool {
    (bytes.len() as u64) < READ_MOST && bytes.iter().all(|byte| *byte == 0)
}

/// The frames of the spool: each begins with a mark that no text holds.
pub(super) fn frames(bytes: &[u8]) -> bool {
    bytes.starts_with(&MARK) || MARK.starts_with(bytes) || zeros(bytes)
}

/// The count of what a session that waits lost.
pub(super) fn loss(bytes: &[u8]) -> bool {
    object(bytes, &["lost", "folder", "since"]) || zeros(bytes)
}

/// The counts of the inputs that the shim dropped, `<reason> <count>` in a line.
pub(super) fn counts(bytes: &[u8]) -> bool {
    let counts = |line: &str, cut| {
        Dropped::ALL
            .iter()
            .any(|why| match line.strip_prefix(why.word()) {
                Some(rest) => rest
                    .strip_prefix(' ')
                    .map_or(cut && rest.is_empty(), |count| {
                        (cut && count.is_empty()) || super::digits(count)
                    }),
                None => cut && why.word().starts_with(line),
            })
    };
    zeros(bytes) || lines(bytes, counts)
}

/// The hash of the last reading of a status line.
pub(super) fn hash(bytes: &[u8]) -> bool {
    bytes.len() <= 64
        && bytes
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The folders whose transcripts are imported, one on a line, each by its full path.
pub(super) fn folders(bytes: &[u8]) -> bool {
    lines(bytes, |line, cut| {
        // `C` and `C:` are the beginning of a full path on Windows, and so is `\`.
        let begins = || {
            let mut letters = line.chars();
            line == "\\"
                || (letters
                    .next()
                    .is_some_and(|drive| drive.is_ascii_alphabetic())
                    && matches!(letters.as_str(), "" | ":"))
        };
        Path::new(line).is_absolute() || (cut && cfg!(windows) && begins())
    })
}

/// The stamps of the inputs taken, one on a line, each alone or with a position after it.
pub(super) fn stamps(bytes: &[u8]) -> bool {
    lines(bytes, |line, cut| {
        let (stamp, position) = line.split_once(' ').unwrap_or((line, "0"));
        let of_a_position = |text: &str| {
            text.bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f' | b'.'))
        };
        of_a_position(position)
            && (Stamp::parse(stamp).is_ok() || (cut && position == "0" && of_a_position(stamp)))
    })
}

/// The log of the daemon: its first line begins with a time and the name of Hive.
pub(super) fn log(bytes: &[u8]) -> bool {
    const BEGINS: &[u8] = b"0000-00-00T00:00:00.000Z hive";
    bytes.iter().zip(BEGINS).all(|(byte, form)| {
        if form.is_ascii_digit() {
            byte.is_ascii_digit()
        } else {
            byte == form
        }
    })
}

/// An input of a hook, as the harness gave it: a file of its own in the form of earlier builds.
pub(super) fn hook(bytes: &[u8]) -> bool {
    object(bytes, &["hook_event_name", "session_id"]) || zeros(bytes)
}

/// A body of the store, whose hash is its name: two digits for the folder, and the others.
pub(super) fn body(path: &Path, bytes: &[u8]) -> bool {
    let name = |path: &Path| path.file_name()?.to_str().map(str::to_ascii_lowercase);
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    path.parent()
        .and_then(name)
        .zip(name(path))
        .is_some_and(|(folder, rest)| digest == folder + &rest)
}

/// The journal of a database of Hive that is gone, where it holds the first page.
pub(super) fn journal(path: &Path, _: &[u8]) -> bool {
    guard::is_journal_of_hive(path)
}

/// Whether bytes are an object of JSON that has each of `keys`, or the beginning of an object whose
/// first key is one of them.
pub(super) fn object(bytes: &[u8], keys: &[&str]) -> bool {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(value) => value
            .as_object()
            .is_some_and(|object| keys.iter().all(|key| object.contains_key(*key))),
        Err(error) if error.is_eof() => bytes.strip_prefix(b"{").is_some_and(|rest| {
            let rest = rest.trim_ascii_start();
            keys.iter().any(|key| {
                let key = format!("\"{key}\"");
                rest.starts_with(key.as_bytes()) || key.as_bytes().starts_with(rest)
            })
        }),
        Err(_) => false,
    }
}

/// Whether each line of a text is `one`. The last is cut where no end of a line stands after it.
fn lines(bytes: &[u8], one: impl Fn(&str, bool) -> bool) -> bool {
    let text = match core::str::from_utf8(bytes) {
        Ok(text) => text,
        // A letter that is cut at the end is left out.
        Err(error) if error.error_len().is_none() => {
            core::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default()
        }
        Err(_) => return false,
    };
    text.split_inclusive('\n')
        .all(|line| match line.strip_suffix('\n') {
            Some(line) => one(line, false),
            None => one(line, true),
        })
}
