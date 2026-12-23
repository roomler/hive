//! The one memory of the importer: the file that each session is bound to, and the marks, each by
//! the identity of a file or a folder ([`super::importer`]). It is kept in a file of the home
//! beside the list of folders ([`file`]), written whole as the list is, and read as the list is
//! when the importer starts: only where the file is the user's own, a plain file that no one else
//! may change. A start fails where it is not, or does not read as a memory, with an error that
//! names the file.
//!
//! The memory holds no line of a transcript. It names the path where each bound file was last
//! found, as the hint of the file that takes the session over where the bound file is not found;
//! the identities of the folders above it; whether the session is marked; from where the lines of
//! the file may be shown; the marked files and folders; and for each marked folder that kept its
//! mark after a pass, the files that it handed its mark to. A memory written before an identity on
//! Linux held the time of its birth holds identities without it, and each gets it where a tick
//! first finds its file or folder ([`Memory::adopt`]). A memory of a build that took a want of open
//! files for a refusal names no doubted files, which is how it is known ([`Memory::older`]): each
//! of its marks is doubted, but one that a folder handed on which it still marks, until a tick finds
//! the file ([`super::importer`], The marks of an older build). It grows with the sessions of the
//! user, as the progress in the log does, and with the files and the folders of the user that a
//! refusal marked: what another account owns is never marked.
//!
//! A field that the memory does not know is passed over, so a memory of a later build that added
//! one reads here, and the memory that this build writes reads in a build of before its fields. A
//! memory of before a field was added lacks it: a binding with no `from` shows its file from its
//! start, as that build knew of no other place, also where it had read the file on from its end
//! after a mark. A build of before the field that writes the memory again leaves it out, and the
//! place is lost with it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::folders;
use super::handle::Identity;
use crate::daemon::home::{make_own_folder, read_own, write_own};

/// The most bytes of the file of the memory that a start reads.
pub(super) const MEMORY_MOST: usize = 64 * 1024 * 1024;

/// The file that a session is bound to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Binding {
    /// Its identity.
    pub(super) identity: Identity,
    /// Where a tick last found it: the file at that path is tried first where a tick does not find
    /// it. It stays in the daemon's home and is never written to the log.
    pub(super) hint: PathBuf,
    /// The identities of the folders above it, from the listed folder to the one that holds it,
    /// where a tick last found it.
    pub(super) above: Vec<Identity>,
    /// Whether the session is marked: its first read reads on from the end of what its file holds.
    pub(super) marked: bool,
    /// The byte from which the lines of the file may be shown: a line that starts before it may be
    /// another account's ([`super::importer`], From where a file may be shown).
    pub(super) from: u64,
}

/// The memory of the importer.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Memory {
    /// The file of each session, by the key of the session.
    pub(super) bindings: BTreeMap<String, Binding>,
    /// The marked files and folders.
    pub(super) marked: BTreeSet<Identity>,
    /// For each marked folder that kept its mark after a pass, the files that it handed it to.
    pub(super) handed: BTreeMap<Identity, BTreeSet<Identity>>,
    /// The files that an older build may have marked, or read on from their ends, for a want of
    /// open files, and that no tick found since.
    pub(super) doubted: BTreeSet<Identity>,
    /// Whether it was read from a file that names no doubted files, as an older build wrote it. No
    /// file holds this.
    pub(super) older: bool,
}

/// The file of the memory of the importer of `harness` in `home`, beside the list of folders.
pub(super) fn file(home: &Path, harness: &str) -> PathBuf {
    home.join(folders::FOLDER).join(format!("{harness}.memory"))
}

impl Memory {
    /// The memory of the importer of `harness` in `home`: empty where its file is not there. A file
    /// that is not the user's own, or that does not read as a memory, is the error, which names the
    /// file.
    pub(super) fn read(home: &Path, harness: &str) -> io::Result<Self> {
        let path = file(home, harness);
        let named = |kind: io::ErrorKind, why: &dyn std::fmt::Display| {
            io::Error::new(
                kind,
                format!("the memory of the import, {}: {why}", path.display()),
            )
        };
        match read_own(&path, MEMORY_MOST) {
            Ok(bytes) => Self::of(&bytes)
                .ok_or_else(|| named(io::ErrorKind::InvalidData, &"it does not read as a memory")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(named(error.kind(), &error)),
        }
    }

    /// Writes the memory to its file, whole.
    pub(super) fn write(&self, home: &Path, harness: &str) -> io::Result<()> {
        #[cfg(test)]
        super::handle::open::one_more()?;
        let path = file(home, harness);
        if let Some(folder) = path.parent() {
            make_own_folder(folder)?;
        }
        write_own(&path, self.text().as_bytes())
    }

    /// The identities of the memory that hold no time of birth.
    pub(super) fn unborn(&self) -> BTreeSet<Identity> {
        let mut identities = self.identities();
        identities.retain(|identity| identity.born.is_none());
        identities
    }

    /// Every identity of the memory.
    pub(super) fn identities(&self) -> BTreeSet<Identity> {
        let bound = self
            .bindings
            .values()
            .flat_map(|binding| std::iter::once(&binding.identity).chain(&binding.above));
        let handed = self
            .handed
            .iter()
            .flat_map(|(folder, files)| std::iter::once(folder).chain(files));
        bound
            .chain(&self.marked)
            .chain(handed)
            .chain(&self.doubted)
            .copied()
            .collect()
    }

    /// Puts `new` in the place of `old` everywhere in the memory: the same file or folder, whose
    /// identity the memory kept without the time of its birth.
    pub(super) fn adopt(&mut self, old: Identity, new: Identity) {
        for binding in self.bindings.values_mut() {
            for identity in std::iter::once(&mut binding.identity).chain(&mut binding.above) {
                if *identity == old {
                    *identity = new;
                }
            }
        }
        for identities in [&mut self.marked, &mut self.doubted] {
            if identities.remove(&old) {
                identities.insert(new);
            }
        }
        if let Some(files) = self.handed.remove(&old) {
            self.handed.entry(new).or_default().extend(files);
        }
        for files in self.handed.values_mut() {
            if files.remove(&old) {
                files.insert(new);
            }
        }
    }

    /// The memory as its file holds it.
    fn text(&self) -> String {
        let bindings: Vec<Value> = self
            .bindings
            .iter()
            .map(|(key, binding)| {
                json!({
                    "key": key,
                    "file": identity_value(binding.identity),
                    "hint": path_value(&binding.hint),
                    "above": binding.above.iter().copied().map(identity_value).collect::<Vec<_>>(),
                    "marked": binding.marked,
                    "from": binding.from,
                })
            })
            .collect();
        let handed: Vec<Value> = self
            .handed
            .iter()
            .map(|(folder, files)| {
                json!([
                    identity_value(*folder),
                    files
                        .iter()
                        .copied()
                        .map(identity_value)
                        .collect::<Vec<_>>()
                ])
            })
            .collect();
        json!({
            "bindings": bindings,
            "marked": self.marked.iter().copied().map(identity_value).collect::<Vec<_>>(),
            "handed": handed,
            "doubted": self.doubted.iter().copied().map(identity_value).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// The memory that `bytes` hold as [`Memory::text`] writes it, `None` where they do not. Where
    /// they name no doubted files, each marked file and the file of each marked session is doubted,
    /// but one that a folder handed its mark to which is marked still. An older build let the mark of
    /// a folder go in the look in which all under it passed, and the files that it had handed it to
    /// are doubted as any other.
    fn of(bytes: &[u8]) -> Option<Self> {
        let value: Value = serde_json::from_slice(bytes).ok()?;
        let identities = |value: &Value| -> Option<Vec<Identity>> {
            value.as_array()?.iter().map(identity_of).collect()
        };
        let mut memory = Self::default();
        for binding in value.get("bindings")?.as_array()? {
            let key = binding.get("key")?.as_str()?.to_owned();
            let binding = Binding {
                identity: identity_of(binding.get("file")?)?,
                hint: path_of(binding.get("hint")?)?,
                above: identities(binding.get("above")?)?,
                marked: binding.get("marked")?.as_bool()?,
                from: match binding.get("from") {
                    Some(from) => from.as_u64()?,
                    None => 0,
                },
            };
            memory.bindings.insert(key, binding);
        }
        memory.marked = identities(value.get("marked")?)?.into_iter().collect();
        for entry in value.get("handed")?.as_array()? {
            let [folder, files] = entry.as_array()?.as_slice() else {
                return None;
            };
            let files = identities(files)?.into_iter().collect();
            memory.handed.insert(identity_of(folder)?, files);
        }
        if let Some(doubted) = value.get("doubted") {
            memory.doubted = identities(doubted)?.into_iter().collect();
        } else {
            memory.older = true;
            let sessions = memory.bindings.values().filter(|binding| binding.marked);
            memory.doubted = sessions
                .map(|binding| binding.identity)
                .chain(memory.marked.iter().copied())
                .filter(|file| !memory.handed.values().any(|files| files.contains(file)))
                .collect();
        }
        Some(memory)
    }
}

/// An identity as the file of the memory holds it: the volume, the number in it and, where the
/// identity holds one, the time of birth, in decimal, joined by colons, since a number of 128 bits
/// is no number of JSON.
fn identity_value(identity: Identity) -> Value {
    let Identity { volume, file, born } = identity;
    Value::from(match born {
        Some(born) => format!("{volume}:{file}:{born}"),
        None => format!("{volume}:{file}"),
    })
}

/// The identity that `value` holds ([`identity_value`]).
fn identity_of(value: &Value) -> Option<Identity> {
    let (volume, rest) = value.as_str()?.split_once(':')?;
    let (file, born) = match rest.split_once(':') {
        Some((file, born)) => (file, Some(born.parse().ok()?)),
        None => (rest, None),
    };
    Some(Identity {
        volume: volume.parse().ok()?,
        file: file.parse().ok()?,
        born,
    })
}

/// A path as the file of the memory holds it: its text where it is UTF-8, and otherwise the array
/// of its units, the bytes of its name on Unix and its UTF-16 units on Windows, so that no path is
/// written as another.
fn path_value(path: &Path) -> Value {
    if let Some(text) = path.to_str() {
        return Value::from(text);
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Value::from(path.as_os_str().as_bytes().to_vec())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt as _;
        Value::from(path.as_os_str().encode_wide().collect::<Vec<u16>>())
    }
    #[cfg(not(any(unix, windows)))]
    Value::from(path.to_string_lossy().as_ref())
}

/// The path that `value` holds ([`path_value`]): `None` where it is neither a text nor an array of
/// the units of a path.
fn path_of(value: &Value) -> Option<PathBuf> {
    if let Some(text) = value.as_str() {
        return Some(PathBuf::from(text));
    }
    let units = value.as_array()?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        let bytes = units
            .iter()
            .map(|unit| unit.as_u64().and_then(|unit| u8::try_from(unit).ok()))
            .collect::<Option<Vec<u8>>>()?;
        Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt as _;
        let wide = units
            .iter()
            .map(|unit| unit.as_u64().and_then(|unit| u16::try_from(unit).ok()))
            .collect::<Option<Vec<u16>>>()?;
        Some(PathBuf::from(std::ffi::OsString::from_wide(&wide)))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = units;
        None
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The memory reads back as it was written, a path that is not UTF-8 among it on the systems
    /// that name files so, and an empty home holds an empty memory.
    #[test]
    fn the_memory_reads_back_as_it_was_written() {
        let home = Home::new("import-memory").unwrap();
        assert_eq!(
            Memory::read(home.folder(), "claude-code").unwrap(),
            Memory::default()
        );
        let folder = Identity {
            volume: 7,
            file: u128::MAX,
            born: Some(1_700_000_000_123_456_789),
        };
        let file = Identity {
            volume: 7,
            file: 9,
            born: None,
        };
        #[cfg(unix)]
        let odd = {
            use std::os::unix::ffi::OsStringExt as _;
            PathBuf::from(std::ffi::OsString::from_vec(vec![b'a', 0xff]))
        };
        #[cfg(not(unix))]
        let odd = PathBuf::from("p-one");
        let memory = Memory {
            bindings: BTreeMap::from([(
                "10000000-0000-4000-8000-000000000001".to_owned(),
                Binding {
                    identity: file,
                    hint: odd.join("10000000-0000-4000-8000-000000000001.jsonl"),
                    above: vec![folder],
                    marked: true,
                    from: u64::MAX,
                },
            )]),
            marked: BTreeSet::from([folder, file]),
            handed: BTreeMap::from([(folder, BTreeSet::from([file]))]),
            doubted: BTreeSet::from([file]),
            older: false,
        };
        memory.write(home.folder(), "claude-code").unwrap();
        assert_eq!(Memory::read(home.folder(), "claude-code").unwrap(), memory);
        std::fs::write(file_of(&home), b"{}").unwrap();
        let error = Memory::read(home.folder(), "claude-code").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains(&file_of(&home).display().to_string()),
            "the error names the file: {error}"
        );
    }

    /// The place from which a file may be shown is a field that was added. The memory that this
    /// build writes is the memory of before with that field beside its others, so a build that
    /// reads the others by their names, as this one does, reads it; a memory of before reads with
    /// the place 0; a field that this build does not know is passed over, wherever it stands; and
    /// a place that is no number of bytes is no memory.
    #[test]
    fn a_memory_of_before_or_after_a_field_was_added_reads() {
        let before = r#"{"bindings":[{"key":"one","file":"7:9","hint":"p-one","above":["7:2:20"],"marked":true}],"marked":["7:2:20"],"handed":[["7:2:20",["7:9"]]],"doubted":[]}"#;
        let of = |file: u128, born: Option<u128>| Identity {
            volume: 7,
            file,
            born,
        };
        let folder = of(2, Some(20));
        let memory = |from: u64| Memory {
            bindings: BTreeMap::from([(
                "one".to_owned(),
                Binding {
                    identity: of(9, None),
                    hint: PathBuf::from("p-one"),
                    above: vec![folder],
                    marked: true,
                    from,
                },
            )]),
            marked: BTreeSet::from([folder]),
            handed: BTreeMap::from([(folder, BTreeSet::from([of(9, None)]))]),
            ..Memory::default()
        };
        assert_eq!(Memory::of(before.as_bytes()), Some(memory(0)));
        // And so does a memory of the build before that one, which named no doubted files.
        let older = Memory::of(before.replace(r#","doubted":[]"#, "").as_bytes()).unwrap();
        assert!(older.older);
        assert_eq!(older.bindings, memory(0).bindings);
        // What this build writes, without the one field, is what the build of before wrote.
        let mut written: Value = serde_json::from_str(&memory(512).text()).unwrap();
        let from = written["bindings"][0]
            .as_object_mut()
            .unwrap()
            .remove("from");
        assert_eq!(from, Some(json!(512)));
        assert_eq!(written, serde_json::from_str::<Value>(before).unwrap());
        // A field of a later build, of the memory and of a binding.
        let mut later: Value = serde_json::from_str(&memory(512).text()).unwrap();
        later["later"] = json!([1]);
        later["bindings"][0]["later"] = json!({"n": 1});
        assert_eq!(Memory::of(later.to_string().as_bytes()), Some(memory(512)));
        for wrong in [json!(-1), json!("512"), json!(0.5), Value::Null] {
            later["bindings"][0]["from"] = wrong;
            assert_eq!(Memory::of(later.to_string().as_bytes()), None);
        }
    }

    /// An identity that the memory kept without the time of its birth gets it wherever it stands,
    /// and no other identity changes.
    #[test]
    fn an_identity_gets_the_time_of_its_birth_wherever_it_stands() {
        let of = |file: u128, born: Option<u128>| Identity {
            volume: 7,
            file,
            born,
        };
        let memory = |folder: Identity, file: Identity| Memory {
            bindings: BTreeMap::from([(
                "one".to_owned(),
                Binding {
                    identity: file,
                    hint: PathBuf::from("p-one"),
                    above: vec![of(1, Some(1)), folder],
                    marked: false,
                    from: 7,
                },
            )]),
            marked: BTreeSet::from([folder, file, of(1, Some(1))]),
            handed: BTreeMap::from([(folder, BTreeSet::from([file, of(4, None)]))]),
            doubted: BTreeSet::from([file]),
            older: false,
        };
        let mut adopted = memory(of(2, None), of(3, None));
        assert_eq!(
            adopted.unborn(),
            BTreeSet::from([of(2, None), of(3, None), of(4, None)])
        );
        adopted.adopt(of(2, None), of(2, Some(20)));
        adopted.adopt(of(3, None), of(3, Some(30)));
        assert_eq!(adopted, memory(of(2, Some(20)), of(3, Some(30))));
        assert_eq!(adopted.unborn(), BTreeSet::from([of(4, None)]));
    }

    /// A memory of an older build, which names no doubted files, doubts each mark of a file and the
    /// file of each marked session, but one that a folder handed its mark to; and one that names
    /// them is taken at its word, though it names none.
    #[test]
    fn the_marks_of_an_older_build_are_doubted() {
        let of = |file: u128| Identity {
            volume: 7,
            file,
            born: None,
        };
        let bound = |file: u128, marked: bool| {
            let binding = Binding {
                identity: of(file),
                hint: PathBuf::from("p-one"),
                above: Vec::new(),
                marked,
                from: 0,
            };
            (format!("s-{file}"), binding)
        };
        let memory = Memory {
            bindings: BTreeMap::from([bound(1, true), bound(2, false), bound(3, true)]),
            marked: BTreeSet::from([of(3), of(4), of(5), of(9)]),
            handed: BTreeMap::from([(of(9), BTreeSet::from([of(3), of(5)]))]),
            ..Memory::default()
        };
        assert_eq!(Memory::of(memory.text().as_bytes()), Some(memory.clone()));
        let mut text: Value = serde_json::from_str(&memory.text()).unwrap();
        text.as_object_mut().unwrap().remove("doubted");
        let older = Memory {
            doubted: BTreeSet::from([of(1), of(4), of(9)]),
            older: true,
            ..memory
        };
        assert_eq!(Memory::of(text.to_string().as_bytes()), Some(older));
    }

    /// A file of the memory that is not the user's own fails the start with an error that names the
    /// file, so that the person knows which file to look at.
    #[cfg(unix)]
    #[test]
    fn a_file_of_the_memory_that_is_not_the_users_own_names_the_file() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = Home::new("import-memory-own").unwrap();
        Memory::default()
            .write(home.folder(), "claude-code")
            .unwrap();
        std::fs::set_permissions(file_of(&home), std::fs::Permissions::from_mode(0o666)).unwrap();
        let error = Memory::read(home.folder(), "claude-code").unwrap_err();
        assert!(
            error.to_string().contains("others may change it"),
            "{error}"
        );
        assert!(
            error
                .to_string()
                .contains(&file_of(&home).display().to_string()),
            "the error names the file: {error}"
        );
    }

    fn file_of(home: &Home) -> PathBuf {
        file(home.folder(), "claude-code")
    }
}
