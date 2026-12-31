//! The objects of a repository as git keeps them, and what differs between two commits.
//!
//! One process of `git cat-file --batch` gives an object by its name, one after the other. It gives
//! the bytes that are stored: no filter, no conversion and no program for a diff has a part in it,
//! and it does not look into a submodule. What differs is worked out here from the trees, so nothing
//! that a session can write into the settings of the repository decides how it is done.
//!
//! Each answer has an end in time ([`super::git`]). A reader reads [`MOST`] bytes and then no more. A tree that names itself many times over could
//! else keep it busy for ever.

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Error, ErrorKind, Read as _, Result, Write as _};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

use super::git::{Git, GitError, beside};

/// The most bytes that one reader gives, but where a test names fewer: 1 GiB.
pub const MOST: u64 = 1 << 30;

/// What an object costs of [`MOST`] beside its bytes, for the question and its answer.
const EACH: u64 = 64;

/// The mode of a folder in a tree.
const FOLDER: &str = "40000";

/// An object of git.
struct Object {
    id: String,
    sort: String,
    bytes: Vec<u8>,
}

/// What a tree holds under a name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// Its mode, as `100644`.
    pub mode: String,
    /// The object.
    pub object: String,
}

impl Entry {
    /// Whether it is a file with text or bytes of its own, and so no link and no other repository.
    pub fn is_file(&self) -> bool {
        self.mode.starts_with("100")
    }
}

/// A path that is not the same in two trees.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// The path below the root. A sign that is no UTF-8 is replaced by `U+FFFD`.
    pub path: String,
    /// What stood there, no folder.
    pub was: Option<Entry>,
    /// What stands there, no folder.
    pub is: Option<Entry>,
}

/// A process of git that gives objects.
pub struct Objects {
    git: Git,
    child: Child,
    /// The next name, with the most bytes that its object may have.
    asks: Sender<(String, u64)>,
    says: Receiver<Result<Object>>,
    left: u64,
}

impl Objects {
    /// Starts the process in the repository of `git`.
    pub fn open(git: &Git) -> std::result::Result<Self, GitError> {
        // Nobody reads what it says of an error. A pipe that is full would stop it, and one that is closed
        // would end it.
        let mut child = git.start(&["cat-file", "--batch"], Stdio::null())?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let (asks, asked) = channel::<(String, u64)>();
        let (says, said) = channel();
        // From here on it is ended with this one, whatever fails.
        let objects = Self {
            git: git.clone(),
            child,
            asks,
            says: said,
            left: git.reads,
        };
        let (Some(mut stdin), Some(stdout)) = (stdin, stdout) else {
            return Err(GitError::NotStarted(ErrorKind::BrokenPipe));
        };
        let mut stdout = BufReader::new(stdout);
        beside(move || {
            for (name, most) in asked {
                let object = answer(&mut stdin, &mut stdout, &name, most);
                if says.send(object).is_err() {
                    break;
                }
            }
        })?;
        Ok(objects)
    }

    /// Whether it gives nothing more, since it gave all that it may or was stopped in an answer.
    pub fn is_used_up(&self) -> bool {
        self.left < EACH
    }

    /// The object of a name, the id of one or `<id>^{tree}`. After an answer that was not read to its
    /// end nothing more is asked, since the next one would not be known from it.
    fn object(&mut self, name: &str) -> Result<Object> {
        let left = std::mem::take(&mut self.left);
        let left = left.checked_sub(EACH).ok_or(ErrorKind::QuotaExceeded)?;
        if name.contains(['\n', '\r']) {
            return Err(ErrorKind::InvalidInput.into());
        }
        let asked = self.asks.send((name.to_owned(), left));
        asked.map_err(|_| ErrorKind::BrokenPipe)?;
        let said = self.git.wait("cat-file", &self.says);
        let object = said.map_err(|_| ErrorKind::TimedOut)?;
        match &object {
            Ok(object) => self.left = left - object.bytes.len() as u64,
            Err(error) if error.kind() == ErrorKind::NotFound => self.left = left,
            Err(_) => {}
        }
        object
    }

    /// The bytes of a file by its object.
    pub fn file(&mut self, id: &str) -> Result<Vec<u8>> {
        let object = self.object(id)?;
        if object.sort != "blob" {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(object.bytes)
    }

    /// The first parent of a commit, by its id, `None` where it has none.
    pub fn parent(&mut self, commit: &str) -> Result<Option<String>> {
        let object = self.object(commit)?;
        if object.sort != "commit" {
            return Err(ErrorKind::InvalidData.into());
        }
        // What the person wrote stands behind an empty line.
        let mut head = object.bytes.split(|byte| *byte == b'\n');
        let line = head
            .by_ref()
            .take_while(|line| !line.is_empty())
            .find_map(|line| line.strip_prefix(b"parent "));
        Ok(line.map(|id| String::from_utf8_lossy(id).into_owned()))
    }

    /// What a tree holds, by name.
    fn tree(&mut self, name: &str) -> Result<BTreeMap<Vec<u8>, Entry>> {
        let object = self.object(name)?;
        if object.sort != "tree" {
            return Err(ErrorKind::InvalidData.into());
        }
        entries(&object.bytes, object.id.len() / 2)
            .ok_or_else(|| Error::from(ErrorKind::InvalidData))
    }

    /// The paths that differ between two commits, or that a commit holds where `was` is none, in the
    /// order of their names.
    pub fn changes(&mut self, was: Option<&str>, is: &str) -> Result<Vec<Change>> {
        let tree = |commit: &str| format!("{commit}^{{tree}}");
        let mut open = vec![(String::new(), was.map(tree), Some(tree(is)))];
        let mut found = Vec::new();
        while let Some((folder, was, is)) = open.pop() {
            let mut read = |tree: Option<String>| match tree {
                Some(tree) => self.tree(&tree),
                None => Ok(BTreeMap::new()),
            };
            let (mut was, mut is) = (read(was)?, read(is)?);
            let names: Vec<Vec<u8>> = was.keys().chain(is.keys()).cloned().collect();
            for name in names {
                let (was, is) = (was.remove(&name), is.remove(&name));
                if was == is {
                    continue;
                }
                let path = format!("{folder}{}", String::from_utf8_lossy(&name));
                let (old, was) = apart(was);
                let (new, is) = apart(is);
                if old.is_some() || new.is_some() {
                    open.push((format!("{path}/"), old, new));
                }
                if was.is_some() || is.is_some() {
                    found.push(Change { path, was, is });
                }
            }
        }
        found.sort_by(|one, other| one.path.cmp(&other.path));
        Ok(found)
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        // It waits for a question, and holds nothing that it would have to put away.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Asks for an object and reads the answer, where it has no more than `most` bytes.
fn answer(
    asks: &mut ChildStdin,
    says: &mut BufReader<ChildStdout>,
    name: &str,
    most: u64,
) -> Result<Object> {
    asks.write_all(format!("{name}\n").as_bytes())?;
    asks.flush()?;
    let mut head = String::new();
    says.read_line(&mut head)?;
    let head: Vec<&str> = head.trim_end().split(' ').collect();
    let [id, sort, size] = head.as_slice() else {
        let missing = head.last() == Some(&"missing");
        return Err(if missing {
            ErrorKind::NotFound.into()
        } else {
            ErrorKind::InvalidData.into()
        });
    };
    let size: u64 = size.parse().map_err(|_| ErrorKind::InvalidData)?;
    if size > most {
        return Err(ErrorKind::QuotaExceeded.into());
    }
    let mut bytes = Vec::new();
    says.by_ref().take(size + 1).read_to_end(&mut bytes)?;
    if bytes.pop() != Some(b'\n') || bytes.len() as u64 != size {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok(Object {
        id: (*id).to_owned(),
        sort: (*sort).to_owned(),
        bytes,
    })
}

/// An entry as the tree of a folder, or as what is none.
fn apart(entry: Option<Entry>) -> (Option<String>, Option<Entry>) {
    match entry {
        Some(entry) if entry.mode == FOLDER => (Some(entry.object), None),
        other => (None, other),
    }
}

/// The entries of a tree as it is stored: a mode, a space, a name, a zero byte and the `long` bytes
/// of an id each. `None` where the bytes are something else.
fn entries(mut bytes: &[u8], long: usize) -> Option<BTreeMap<Vec<u8>, Entry>> {
    let mut found = BTreeMap::new();
    while !bytes.is_empty() {
        let end = bytes.iter().position(|byte| *byte == 0)?;
        let (head, rest) = (&bytes[..end], &bytes[end + 1..]);
        let space = head.iter().position(|byte| *byte == b' ')?;
        let mode = std::str::from_utf8(&head[..space]).ok()?.to_owned();
        let object = rest.get(..long).filter(|id| !id.is_empty())?;
        let object = object.iter().map(|byte| format!("{byte:02x}")).collect();
        found.insert(head[space + 1..].to_vec(), Entry { mode, object });
        bytes = &rest[long..];
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_is_read_whole_or_not_at_all() {
        let bytes = b"100644 a b\0\x01\x0240000 c\0\x03\xff";
        let read = entries(bytes, 2).expect("a tree");
        let entry = |mode: &str, object: &str| Entry {
            mode: mode.into(),
            object: object.into(),
        };
        let expected = [
            (b"a b".to_vec(), entry("100644", "0102")),
            (b"c".to_vec(), entry(FOLDER, "03ff")),
        ];
        assert_eq!(read, BTreeMap::from(expected));
        assert_eq!(entries(&bytes[..bytes.len() - 1], 2), None);
        assert_eq!(entries(b"100644\0\x01\x02", 2), None);
    }
}
