//! The registry of sessions to restore: `<session>.json`, one JSON object for each session.
//!
//! Of an entry its session, how it began and the session that it went on from are read, and
//! nothing else. The command line that started the session may hold a secret, and paths name the
//! folders of the person: neither is read into anything, not even to be masked, and no error says a
//! word of what a file holds. That a session ended, and why, is left out as well: the registry
//! cannot name the prompt of an end, and a source that cannot writes none (`session.ended` of the
//! core). An entry without an end says nothing of one.

use std::io;
use std::path::{Path, PathBuf};

use hive_rules::sanitizer::Finder;
use serde::Deserialize;

use super::super::handle::Kind;
use super::{Archive, How, Lineage, Reading, SessionName, Why};

/// The members of an entry that are read. What else it holds is passed over by the reader of the
/// JSON and kept nowhere.
#[derive(Deserialize)]
struct Entry {
    session_id: String,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    continues: Option<String>,
}

/// Reads the registry in the folder `root`, whose entries lie in it. None of `homes` is one ([`super::homes`]).
pub fn read(root: &Path, homes: &[PathBuf], finder: &dyn Finder) -> io::Result<Archive> {
    let mut reading = Reading::new(homes, finder);
    let root = reading.root(root)?;
    for (name, hint) in reading.names(&root, &[]) {
        let Some(named) = name.strip_suffix(".json").and_then(SessionName::of) else {
            reading.leaves(&[&name]);
            continue;
        };
        let Some(file) = reading.opens(&root, &[&name], hint, Kind::File) else {
            continue;
        };
        match reading.bytes(&file).and_then(|bytes| entry(&bytes, named)) {
            Ok(lineage) => {
                reading.archive.entries += 1;
                reading.archive.lineage.extend(lineage);
            }
            Err(why) => reading.keep_out(&[&name], why),
        }
    }
    Ok(reading.done())
}

/// What the entry of the session `named` says of its lineage.
fn entry(bytes: &[u8], named: SessionName) -> Result<Option<Lineage>, Why> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    // The error of the reader can quote what stands in the file, so it goes no further.
    let entry: Entry = serde_json::from_slice(bytes).map_err(|_| Why::Form)?;
    if SessionName::of(&entry.session_id) != Some(named) {
        return Err(Why::Form);
    }
    let from = entry.continues.as_deref().and_then(SessionName::of);
    let how = if entry.source.as_deref() == Some("resume") {
        How::Resumed
    } else {
        How::Unknown
    };
    Ok(from.filter(|from| *from != named).map(|from| Lineage {
        session: named,
        from,
        how,
    }))
}
