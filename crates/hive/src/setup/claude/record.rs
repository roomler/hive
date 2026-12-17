//! The record of setup for one profile, in Hive's home: `<home>/setup/claude/<key>/`.
//!
//! | File | Holds |
//! |---|---|
//! | `before.json` | the settings file before setup, byte for byte, where there was one |
//! | `after.json` | the settings file as setup left it |
//! | `chained.json` | the JSON string of the person's status line command, where there was one |
//! | `record.json` | which of these are there, and what setup made: `{"form":1,"before":true,"chained":false,"made":{"hooks":false,"points":["Stop"]}}` |
//! | `http.json` | in the form `http` alone: the folder of the profile, and the rights of its settings file before setup where there was one: on a system of modes its mode, `{"profile":"<folder>","mode":420}`, and on Windows its owner and DACL as the text of a security descriptor, `{"profile":"<folder>","descriptor":"O:<sid>D:AI(A;ID;FA;;;SY)"}` ([`Http`]) |
//!
//! `record.json` is written last and removed first, so a record that a stopped run left half
//! written is no record. A settings file may hold values of the person's own in its `env`, so each
//! file of the record is written for its owner alone, in the home of its owner. The status line of
//! Hive reads the person's command from `chained.json` ([`chained`]).

use std::io;
use std::path::{Path, PathBuf};

use hive_claude::setup::{Made, Record, chained_command};
use hive_core::id::ProfileKey;
use serde_json::{Value, json};

use super::files::{Files, NotWritten, Rights, write_whole};

/// The form of `record.json` that this build writes and reads.
const FORM: u64 = 1;

/// The file that says what the record holds.
const RECORD: &str = "record.json";
/// The file of the settings before setup.
const BEFORE: &str = "before.json";
/// The file of the settings after setup.
const AFTER: &str = "after.json";
/// The file of the person's status line command.
const CHAINED: &str = "chained.json";

/// The file of a record in the form `http`.
const HTTP: &str = "http.json";

/// What the record of a profile in the form `http` holds beside the files: the folder of the
/// profile, whose entries a turn of the key writes again, and the rights of its settings file
/// before setup, which undo puts back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Http {
    /// The folder of the profile, as setup was given it and made absolute.
    pub profile: PathBuf,
    /// The rights of the settings file before setup, or `None` where there was no file or the
    /// system keeps none.
    pub rights: Option<Rights>,
}

/// The folder of the record of a profile in Hive's home.
pub fn record_folder(home: &Path, key: &ProfileKey) -> PathBuf {
    home.join("setup").join("claude").join(key.as_str())
}

/// Writes the record of a profile, `record.json` last.
pub fn write(files: &dyn Files, folder: &Path, record: &Record) -> Result<(), NotWritten> {
    write_with(files, folder, record, None)
}

/// Writes the record of a profile and, in the form `http`, `http.json`, with `record.json` last.
pub fn write_with(
    files: &dyn Files,
    folder: &Path,
    record: &Record,
    http: Option<&Http>,
) -> Result<(), NotWritten> {
    files.folder(folder)?;
    let whole = |name: &str, bytes: &[u8]| write_whole(files, &folder.join(name), bytes, None);
    if let Some(before) = &record.before {
        whole(BEFORE, before)?;
    }
    whole(AFTER, &record.after)?;
    if let Some(chained) = &record.chained {
        whole(CHAINED, chained)?;
    }
    match http {
        Some(http) => {
            let profile = http.profile.to_str().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the folder of the profile is not Unicode text",
                )
            })?;
            let said = match &http.rights {
                None => json!({"profile": profile}),
                Some(Rights::Mode(mode)) => json!({"profile": profile, "mode": mode}),
                Some(Rights::Descriptor(text)) => {
                    json!({"profile": profile, "descriptor": text})
                }
            };
            let mut text = serde_json::to_vec_pretty(&said).map_err(io::Error::other)?;
            text.push(b'\n');
            whole(HTTP, &text)?;
        }
        None => match files.remove(&folder.join(HTTP)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        },
    }
    let said = json!({
        "form": FORM,
        "before": record.before.is_some(),
        "chained": record.chained.is_some(),
        "made": {"hooks": record.made.hooks, "points": record.made.points},
    });
    let mut text = serde_json::to_vec_pretty(&said).map_err(io::Error::other)?;
    text.push(b'\n');
    whole(RECORD, &text)
}

/// Reads the record of a profile: `None` where there is none.
pub fn read(files: &dyn Files, folder: &Path) -> io::Result<Option<Record>> {
    let Some(said) = files.read(&folder.join(RECORD))? else {
        return Ok(None);
    };
    let unread = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the record of setup in {} does not read", folder.display()),
        )
    };
    let said: Value = serde_json::from_slice(&said).map_err(|_| unread())?;
    if said.get("form").and_then(Value::as_u64) != Some(FORM) {
        return Err(unread());
    }
    let flag = |name: &str| said.get(name).and_then(Value::as_bool).ok_or_else(unread);
    let file = |name: &str| files.read(&folder.join(name))?.ok_or_else(unread);
    let made = said.get("made").ok_or_else(unread)?;
    let points = made
        .get("points")
        .and_then(Value::as_array)
        .ok_or_else(unread)?
        .iter()
        .map(|point| point.as_str().map(str::to_owned).ok_or_else(unread))
        .collect::<io::Result<Vec<String>>>()?;
    Ok(Some(Record {
        before: if flag("before")? {
            Some(file(BEFORE)?)
        } else {
            None
        },
        after: file(AFTER)?,
        chained: if flag("chained")? {
            Some(file(CHAINED)?)
        } else {
            None
        },
        made: Made {
            hooks: made
                .get("hooks")
                .and_then(Value::as_bool)
                .ok_or_else(unread)?,
            points,
        },
    }))
}

/// What `http.json` of the record of a profile holds: `None` where the record is not in the form
/// `http`.
pub fn read_http(files: &dyn Files, folder: &Path) -> io::Result<Option<Http>> {
    let Some(text) = files.read(&folder.join(HTTP))? else {
        return Ok(None);
    };
    let unread = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} does not read", folder.join(HTTP).display()),
        )
    };
    let said: Value = serde_json::from_slice(&text).map_err(|_| unread())?;
    let profile = said
        .get("profile")
        .and_then(Value::as_str)
        .ok_or_else(unread)?;
    let rights = match (said.get("mode"), said.get("descriptor")) {
        (None | Some(Value::Null), None | Some(Value::Null)) => None,
        (Some(mode), None | Some(Value::Null)) => Some(Rights::Mode(
            mode.as_u64()
                .and_then(|mode| u32::try_from(mode).ok())
                .ok_or_else(unread)?,
        )),
        (None | Some(Value::Null), Some(text)) => Some(Rights::Descriptor(
            text.as_str().ok_or_else(unread)?.to_owned(),
        )),
        (Some(_), Some(_)) => return Err(unread()),
    };
    Ok(Some(Http {
        profile: PathBuf::from(profile),
        rights,
    }))
}

/// The folders of the records in the form `http` in Hive's home, with what each holds: the
/// profiles whose entries a turn of the key writes again, and whose last undo forgets the key.
pub fn in_http(files: &dyn Files, home: &Path) -> io::Result<Vec<(PathBuf, Http)>> {
    let records = home.join("setup").join("claude");
    let mut found = Vec::new();
    for name in files.folders(&records)? {
        let folder = records.join(name);
        if files.read(&folder.join(RECORD))?.is_none() {
            continue;
        }
        if let Some(http) = read_http(files, &folder)? {
            found.push((folder, http));
        }
    }
    Ok(found)
}

/// Removes the record of a profile, `record.json` first, and its folder where it is empty then.
pub fn remove(files: &dyn Files, folder: &Path) -> io::Result<()> {
    for name in [RECORD, BEFORE, AFTER, CHAINED, HTTP] {
        match files.remove(&folder.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    match files.remove_folder(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The person's status line command of the profile `key`, from the record of setup in the home:
/// what Hive's status line runs and prints. `None` where setup kept none, or the record does not
/// read.
pub fn chained(files: &dyn Files, home: &Path, key: &ProfileKey) -> Option<String> {
    read(files, &record_folder(home, key))
        .ok()
        .flatten()
        .as_ref()
        .and_then(chained_command)
}
