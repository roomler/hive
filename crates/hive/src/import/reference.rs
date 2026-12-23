//! The reference model of the import: what the importer hands on, as a pure function of what its
//! ticks see. It is a module of the tests: the play of [`super::play`] holds it to the promise of
//! the guard of the import, and the play on disk of [`super::against`] holds the importer to it,
//! line for line after each tick.
//!
//! A tick sees each listed folder in the order of the list ([`Sight`]): not there, refused whole
//! where the folder itself or the way to it is refused, or walked. A walk gives each folder and
//! each file that it reaches, in its order: the files of a folder by name, then its folders by
//! name, each entered where it passes. Each has its identity, whether the person or the system owns
//! it, and what the judgement of its handle says: of a folder at the walk, and of a file at a read
//! of it, before the read and after it, which the model alone decides to make; a file with the name
//! of a transcript has the key of its name and its lines, and a file of any other name is given for
//! the mark of a folder alone.
//! The model holds what the importer holds:
//!
//! - for each session that a tick bound to a file: the identity of that file, its path as a hint,
//!   the identities of the folders above it up to the listed one, how far it was read, the first
//!   line that was read, and its mark;
//! - the marked objects, by identity, and for each marked folder that keeps its mark after a pass
//!   the files that it handed its mark to;
//! - and in memory alone, lost at a stop, the files whose lines name another session than their
//!   name, the files whose lines named no session when a tick last tried them, each with its length
//!   then, and the ticks since the start.
//!
//! **The memory.** The bindings and the marks are the one memory of the importer, kept across a
//! stop and a start, and a mark is used once. A mark is set on:
//!
//! - a folder that a tick sees refused, a file that a judgement at a read of it refuses, and a
//!   listed folder refused whole, where the person or the system owns it. What another account
//!   owns is never marked, so it cannot grow the memory. A folder that a tick sees refused again
//!   forgets what it handed its mark to, so its next pass hands the mark to each file under it
//!   again;
//! - a session whose bound file is refused, or whose bound file lay, where a tick last found it,
//!   under a folder that a tick sees refused;
//! - each file that the person or the system owns, whatever its name, found under a marked folder
//!   on a tick that finds that folder passing again, once: the folder hands it its mark, and the
//!   file keeps it until its first read, so a tick that the store stops short loses none of it,
//!   and a file that the other account hid by a name is passed over where the person gives it the
//!   name of a transcript again. The folder keeps its mark, and what it handed it to, while the
//!   walk finds a folder under it refused, so a file that lies under it out of the walk's reach at
//!   its pass gets the mark where a later pass finds it under the folder; a pass that finds no
//!   folder under it refused takes the folder's mark away. A folder under it that the tick refuses
//!   is marked in its own right. Its cost: while a folder under it stays refused, one that another
//!   account made there as well, a transcript that the person begins under the folder, or moves,
//!   copies or links into it, is read on from the end of what it holds at its first read there;
//! - the file that a session leaves for another file, always. Where that file takes its session
//!   back, it reads on from its end, so a line of the other account that a reading on from the end
//!   passed over in it is never read. Its cost: a line that the person writes into the file while
//!   the session is bound elsewhere, or before the session left it and not read then, is passed
//!   over, even in a history with no grant at all.
//!
//! The first read of a marked session or of a marked file reads on from the end of what the file
//! holds, passes over what was not read, and takes both marks away.
//!
//! A tick does this, in this order:
//!
//! 1. **The walk and the judgement of each folder.** A refused folder is not entered. A refused
//!    folder, and a listed folder refused whole, is marked. A file is judged at a read of it alone,
//!    in steps 4 and 5: a refused file is marked, and a session whose bound file is refused is
//!    marked.
//! 2. **The bound files found.** Where the walk found the bound file of a session, under the name
//!    of any transcript, the hint and the folders above become those of this tick.
//! 3. **The marks of the folders.** A session whose folders above hold a folder refused on this
//!    tick is marked. A marked folder that the walk entered hands its mark to each file found under
//!    it that it did not hand it to before, and keeps it while a folder under it is refused.
//! 4. **The bindings.** A session whose bound file was not found is taken over by another file of
//!    the session, and a session that no tick bound is bound to a file of the session. The files
//!    of the session are tried, the one at the hinted path first and then the others in the order
//!    of the walk, each that holds a line once: each is read for its first line that names a
//!    session, judged before that read and after it. A refused file is marked and passed; a file
//!    whose line names another session is remembered as such; the first whose line names its key
//!    is chosen. A file whose lines named no session when a tick last tried it is tried again
//!    where its length changed, or on the tick of its key among the ticks of a minute.
//!    The binding moves to the chosen file with its read, so a tick that the store stops before
//!    that read leaves it where it was, and the file that it leaves is marked.
//! 5. **The reads.** In the order of the walk, each bound file found under a name of its session,
//!    and each chosen file, is read where its length differs from how far its session was read,
//!    where a mark stands on it or on its session, where it was chosen, or where its head is due: a
//!    file read before is read for its head on one tick among the [`HEAD_TICKS`] of a minute, the
//!    tick of its key counted from the start ([`spread`]). Each read is judged before it, and a
//!    refused file is marked and not read. Any other file of a session is passed over.
//!
//! A read that no mark stands on follows the file as the follower does: on from how far the
//! session was read where the file begins with the same line, is no shorter and has the end of a
//! line there, and from its start otherwise, so a head read finds a file whose first line changed
//! at the length that was read and reads it again from its start. A part whose lines name another
//! session than the file's name is passed over, and so is the file from then on. A part that the
//! judgement of the handle after the read refuses is dropped, and the file and its session are
//! marked. A tick that the store stops short ends at the part that the store refuses, and the files
//! after it wait for the next tick.
//!
//! A read that finds another file at the path than the walk found, put there between the walk and
//! the read, judges and reads nothing of it, in step 4 and in step 5: the file is not chosen, and a
//! binding stays where it was.
//!
//! **What a tick leaves for the readers.** After a tick the model says of each session which file a
//! reader may show ([`Model::finding`]): refused, where the file that it is bound to or the session
//! is marked, or where it is bound to none and a file of its name is marked or was refused on the
//! tick; the bound file, where the tick found it under a name of its session and no line of it named
//! another session; gone, where the session is bound and neither holds; not looked at, where it is
//! bound to none and the store stopped the tick that found a file of its name; and not sure, where
//! it is bound to none and the tick found no file of its name that it takes, but refused a folder or
//! did not find a listed one. The file is shown
//! from a byte that moves with the reads: to the end of the file where a read took a mark away; with
//! the session to a file that takes it over and begins with the same line, no further than its end;
//! and to the start of a file that takes it over and begins with another.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::importer::{HEAD_TICKS, spread};

/// The identity of a file or a folder, as the system gives it for an open handle.
pub(super) type Id = u64;

/// What one tick sees of the listed folders, in the order of the list.
#[derive(Clone, Debug, Default)]
pub(super) struct Sight {
    /// Each listed folder, in the order of the list.
    pub(super) listed: Vec<Listed>,
}

/// What a tick sees of one listed folder.
#[derive(Clone, Debug)]
pub(super) enum Listed {
    /// It is not there.
    Away,
    /// It is refused whole: the folder itself, or a folder or an entry of the way to it.
    Refused {
        /// The identity of the listed folder.
        id: Id,
        /// Whether the person or the system owns it.
        own: bool,
    },
    /// It is walked.
    Walked {
        /// The identity of the listed folder.
        id: Id,
        /// What the walk reaches under it, in the order of the walk.
        items: Vec<Item>,
    },
}

/// A folder, or a file with the name of a transcript, that a walk reaches.
#[derive(Clone, Debug)]
pub(super) struct Item {
    /// Its identity.
    pub(super) id: Id,
    /// Its path, which the model keeps as the hint of a binding.
    pub(super) path: String,
    /// The identities of the folders above it, from the listed folder to the one that holds it.
    pub(super) above: Vec<Id>,
    /// Whether the person or the system owns it.
    pub(super) own: bool,
    /// What the judgement of its handle says: another account owns it or may write it. A refused
    /// folder is not entered.
    pub(super) refused: bool,
    /// What the judgement of the handle of a file says after a read.
    pub(super) refused_after: bool,
    /// Whether the read of a file finds another file at its path than the walk found.
    pub(super) gone: bool,
    /// What it is.
    pub(super) kind: Kind,
}

/// What a walk reaches.
#[derive(Clone, Debug)]
pub(super) enum Kind {
    /// A folder.
    Folder,
    /// A file with the name of a transcript.
    Transcript(File),
    /// A file of any other name: the walk gives it for the mark of a folder that passes alone.
    Other,
}

impl Item {
    /// The file with the name of a transcript, or `None` for a folder or a file of another name.
    pub(super) fn file(&self) -> Option<&File> {
        match &self.kind {
            Kind::Transcript(file) => Some(file),
            Kind::Folder | Kind::Other => None,
        }
    }
}

/// A file with the name of a transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct File {
    /// The key of the session that its name gives.
    pub(super) key: String,
    /// Its lines, each with its end.
    pub(super) lines: Vec<String>,
}

impl File {
    /// Its length in bytes.
    fn length(&self) -> usize {
        self.lines.iter().map(String::len).sum()
    }

    /// The lines that start at the byte `at`, where a line starts there.
    fn from(&self, at: usize) -> Option<&[String]> {
        let mut start = 0;
        for (index, line) in self.lines.iter().enumerate() {
            if start == at {
                return self.lines.get(index..);
            }
            start += line.len();
        }
        (start == at).then_some(&[])
    }

    /// The lines that end at or before the byte `at`.
    fn before(&self, at: usize) -> Vec<String> {
        let mut end = 0;
        self.lines
            .iter()
            .take_while(|line| {
                end += line.len();
                end <= at
            })
            .cloned()
            .collect()
    }

    /// The session that its first line that names one names.
    pub(super) fn named(&self) -> Option<String> {
        self.lines.iter().find_map(|line| session_of(line))
    }
}

/// The session that a line names, where it names one.
pub(super) fn session_of(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    value.get("sessionId")?.as_str().map(str::to_owned)
}

/// What the model holds.
#[derive(Clone, Debug, Default)]
pub(super) struct Model {
    /// The session of each key that a tick bound.
    sessions: BTreeMap<String, Session>,
    /// The marked objects.
    marked: BTreeSet<Id>,
    /// For each marked folder that kept its mark after a pass, the files that it handed it to.
    handed: BTreeMap<Id, BTreeSet<Id>>,
    /// The files, each with the key of its name, whose lines name another session: memory alone.
    others: BTreeSet<(Id, String)>,
    /// The files whose lines named no session when a tick tried them, each with its length then:
    /// memory alone.
    nameless: BTreeMap<Id, usize>,
    /// The ticks since the start: memory alone.
    ticks: u64,
    /// The files that a judgement refused on the last tick, each with the key of its name.
    refused: BTreeSet<(Id, String)>,
    /// Whether the store stopped the last tick at a part.
    stopped: bool,
}

/// What the readers may show of a session after a tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Finding {
    /// The file at the path, of the identity, from the byte.
    At {
        /// Its path in the tree.
        path: String,
        /// Its identity.
        id: Id,
        /// The byte from which its lines may be shown.
        from: usize,
    },
    /// The tick did not get to a file of it.
    NotLooked,
    /// No file is bound to it.
    NoneListed,
    /// No file is bound to it, and a folder was refused or not there.
    NotSure,
    /// The file that it is bound to is not its transcript any more.
    Gone,
    /// Its file, or the session, is marked or refused.
    Refused,
}

/// A session that a tick bound to a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Session {
    /// The identity of its file.
    pub(super) bound: Id,
    /// The path where a tick last found its file.
    pub(super) hint: String,
    /// The identities of the folders above its file, where a tick last found it.
    pub(super) above: Vec<Id>,
    /// The bytes read.
    pub(super) read: usize,
    /// The first line of its file at the last read.
    pub(super) head: Option<String>,
    /// Whether a refusal marked it.
    pub(super) marked: bool,
    /// The byte from which the lines of its file may be shown.
    pub(super) from: usize,
}

/// What a tick hands on and passes over, each line with the identity of the file that it was read
/// from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Ticked {
    /// The lines handed on, in the order of the parts.
    pub(super) handed: Vec<(Id, String)>,
    /// The lines that a reading on from the end passed over.
    pub(super) passed: Vec<(Id, String)>,
    /// The lines of a file that took its session over, up to how far the session was read, which
    /// the rule of the follower takes as read.
    pub(super) presumed: Vec<(Id, String)>,
    /// The files judged before a read, in the order of the judgements: a tick judges a file only
    /// at a read of it, before the read and after it.
    pub(super) judged: Vec<Id>,
    /// The files read, in the order of the reads, each judged again after its read, whatever became
    /// of what was read.
    pub(super) read: Vec<Id>,
}

impl Model {
    /// The marked objects.
    pub(super) fn marked(&self) -> &BTreeSet<Id> {
        &self.marked
    }

    /// A start of the importer: what it holds in memory alone goes, and its bindings and marks,
    /// which it keeps in its home, stay.
    pub(super) fn start(&mut self) {
        self.others.clear();
        self.nameless.clear();
        self.ticks = 0;
    }

    /// One tick over what it sees, stopped by the store at the part after `short` parts where it
    /// says so.
    pub(super) fn tick(&mut self, sight: &Sight, short: Option<usize>) -> Ticked {
        self.ticks += 1;
        self.refused.clear();
        self.stopped = false;
        // 1. The walk and the judgement of each folder.
        let mut refused: BTreeSet<Id> = BTreeSet::new();
        let mut entered: Vec<Id> = Vec::new();
        let mut files: Vec<(&Item, &File)> = Vec::new();
        // The files of other names, and the folders under a listed folder that the walk refused.
        let mut others: Vec<&Item> = Vec::new();
        let mut refused_under: Vec<&Item> = Vec::new();
        for listed in &sight.listed {
            match listed {
                Listed::Away => {}
                Listed::Refused { id, own } => {
                    refused.insert(*id);
                    if *own {
                        self.mark_folder(*id);
                    }
                }
                Listed::Walked { id, items } => {
                    entered.push(*id);
                    for item in items {
                        match &item.kind {
                            Kind::Transcript(file) => files.push((item, file)),
                            Kind::Folder if item.refused => {
                                refused.insert(item.id);
                                refused_under.push(item);
                                if item.own {
                                    self.mark_folder(item.id);
                                }
                            }
                            Kind::Folder => entered.push(item.id),
                            Kind::Other => others.push(item),
                        }
                    }
                }
            }
        }
        // 2. The bound files found.
        let mut found: BTreeSet<String> = BTreeSet::new();
        for (key, session) in &mut self.sessions {
            let bound = sight.listed.iter().find_map(|listed| match listed {
                Listed::Walked { items, .. } => items
                    .iter()
                    .find(|item| item.id == session.bound && item.file().is_some()),
                _ => None,
            });
            if let Some(item) = bound {
                session.above.clone_from(&item.above);
                session.hint.clone_from(&item.path);
                found.insert(key.clone());
            }
        }
        // 3. The marks of the folders.
        for session in self.sessions.values_mut() {
            if session.above.iter().any(|folder| refused.contains(folder)) {
                session.marked = true;
            }
        }
        for folder in entered {
            if !self.marked.contains(&folder) {
                continue;
            }
            let handed = self.handed.entry(folder).or_default();
            for item in files
                .iter()
                .map(|(item, _)| *item)
                .chain(others.iter().copied())
            {
                if item.own && item.above.contains(&folder) && handed.insert(item.id) {
                    self.marked.insert(item.id);
                }
            }
            if !refused_under
                .iter()
                .any(|item| item.above.contains(&folder))
            {
                self.marked.remove(&folder);
                self.handed.remove(&folder);
            }
        }
        // A file that the tick did not find is tried again where it is found again.
        let present: BTreeSet<Id> = files.iter().map(|(item, _)| item.id).collect();
        self.nameless.retain(|id, _| present.contains(id));
        // 4. The bindings.
        let mut ticked = Ticked::default();
        let mut chosen: BTreeMap<String, Id> = BTreeMap::new();
        let mut keys: Vec<&String> = Vec::new();
        for (_, file) in &files {
            if !keys.contains(&&file.key) {
                keys.push(&file.key);
            }
        }
        for key in keys {
            if found.contains(key) {
                continue;
            }
            // The file at the hinted path first, then the others in the order of the walk.
            let hint = self.sessions.get(key).map(|session| session.hint.clone());
            let mut candidates: Vec<&(&Item, &File)> =
                files.iter().filter(|(_, file)| file.key == *key).collect();
            if let Some(at) = candidates
                .iter()
                .position(|(item, _)| Some(&item.path) == hint.as_ref())
            {
                let hinted = candidates.remove(at);
                candidates.insert(0, hinted);
            }
            let mut tried: BTreeSet<Id> = BTreeSet::new();
            for &&(item, file) in &candidates {
                if self.others.contains(&(item.id, key.clone()))
                    || file.lines.is_empty()
                    || !tried.insert(item.id)
                {
                    continue;
                }
                // A file whose lines named no session is tried again where its length changed, or
                // on the tick of its key among the ticks of a minute.
                if self.nameless.get(&item.id) == Some(&file.length())
                    && !(self.ticks + spread(key)).is_multiple_of(HEAD_TICKS)
                {
                    continue;
                }
                self.nameless.remove(&item.id);
                if item.gone {
                    continue;
                }
                // A read of its first line that names a session, judged before it and after it.
                ticked.judged.push(item.id);
                if item.refused {
                    self.refuse(item.id, key, item.own);
                    continue;
                }
                ticked.read.push(item.id);
                if item.refused_after {
                    self.refuse(item.id, key, item.own);
                    continue;
                }
                match file.named() {
                    Some(named) if named == *key => {
                        chosen.insert(key.clone(), item.id);
                        break;
                    }
                    Some(_) => {
                        self.others.insert((item.id, key.clone()));
                    }
                    None => {
                        self.nameless.insert(item.id, file.length());
                    }
                }
            }
        }
        // 5. The reads.
        let mut done: BTreeSet<Id> = BTreeSet::new();
        let mut parts = 0;
        for (item, file) in files {
            let key = &file.key;
            let taken = chosen.get(key) == Some(&item.id);
            let session = match self.sessions.get(key) {
                Some(session) if taken => Session {
                    bound: item.id,
                    hint: item.path.clone(),
                    above: item.above.clone(),
                    ..session.clone()
                },
                Some(session) if found.contains(key) && session.bound == item.id => session.clone(),
                None if taken => Session {
                    bound: item.id,
                    hint: item.path.clone(),
                    above: item.above.clone(),
                    read: 0,
                    head: None,
                    marked: false,
                    from: 0,
                },
                _ => continue,
            };
            if self.others.contains(&(item.id, key.clone())) || !done.insert(item.id) {
                continue;
            }
            let length = file.length();
            let marked = session.marked || self.marked.contains(&item.id);
            // The head of a file read before is read on the tick of its key among the ticks of a
            // minute, whatever its length.
            let head = session.read > 0 && (self.ticks + spread(key)).is_multiple_of(HEAD_TICKS);
            if (length == session.read && !marked && !taken && !head) || item.gone {
                continue;
            }
            ticked.judged.push(item.id);
            if item.refused {
                self.refuse(item.id, key, item.own);
                continue;
            }
            let same = session.read == 0
                || (length >= session.read
                    && file.lines.first() == session.head.as_ref()
                    && file.from(session.read).is_some());
            let from = if same { session.read } else { 0 };
            let lines: Vec<String> = file.from(from).unwrap_or_default().to_vec();
            ticked.read.push(item.id);
            if item.refused_after {
                self.refuse(item.id, key, item.own);
                continue;
            }
            // From where its lines may be shown.
            let left = self.sessions.get(key).map(|left| left.bound);
            let copy = file.lines.first() == session.head.as_ref();
            let shown = if marked {
                length
            } else if left == Some(item.id) || copy {
                session.from.min(length)
            } else {
                0
            };
            let read = if marked {
                ticked
                    .passed
                    .extend(lines.into_iter().map(|line| (item.id, line)));
                self.marked.remove(&item.id);
                length
            } else if lines.is_empty() {
                from
            } else if lines
                .iter()
                .any(|line| session_of(line).is_some_and(|named| named != *key))
            {
                self.others.insert((item.id, key.clone()));
                continue;
            } else if short == Some(parts) {
                self.stopped = true;
                break;
            } else {
                parts += 1;
                ticked
                    .handed
                    .extend(lines.into_iter().map(|line| (item.id, line)));
                length
            };
            if taken {
                ticked
                    .presumed
                    .extend(file.before(from).into_iter().map(|line| (item.id, line)));
                if let Some(left) = self.sessions.get(key).map(|left| left.bound) {
                    self.marked.insert(left);
                }
            }
            self.sessions.insert(
                key.clone(),
                Session {
                    read,
                    head: file.lines.first().cloned(),
                    marked: false,
                    from: shown,
                    ..session
                },
            );
        }
        ticked
    }

    /// A folder that a tick sees refused, where the person or the system owns it: marked anew, so
    /// that its next pass hands its mark to every file under it again.
    fn mark_folder(&mut self, id: Id) {
        self.marked.insert(id);
        self.handed.remove(&id);
    }

    /// The session `key` as the bindings and the marks of the home give it before the first tick after
    /// a start, where no mark stands on its file, on it or on a folder over its file.
    pub(super) fn kept(&self, key: &str) -> Option<&Session> {
        let session = self.sessions.get(key)?;
        let marked = session.marked
            || self.marked.contains(&session.bound)
            || session.above.iter().any(|over| self.marked.contains(over));
        (!marked).then_some(session)
    }

    /// What the readers may show of the session `key` after the last tick, which saw `sight`.
    pub(super) fn finding(&self, key: &str, sight: &Sight) -> Finding {
        let mut named = sight
            .listed
            .iter()
            .filter_map(|listed| match listed {
                Listed::Walked { items, .. } => Some(items),
                Listed::Away | Listed::Refused { .. } => None,
            })
            .flatten()
            .filter(|item| item.file().is_some_and(|file| file.key == key));
        let Some(session) = self.sessions.get(key) else {
            let named: Vec<&Item> = named.collect();
            return if named.iter().any(|item| {
                self.marked.contains(&item.id) || self.refused.contains(&(item.id, key.to_owned()))
            }) {
                Finding::Refused
            } else if self.stopped && !named.is_empty() {
                Finding::NotLooked
            } else if sight.listed.iter().any(|listed| match listed {
                Listed::Away | Listed::Refused { .. } => true,
                Listed::Walked { items, .. } => items
                    .iter()
                    .any(|item| matches!(item.kind, Kind::Folder) && item.refused),
            }) {
                Finding::NotSure
            } else {
                Finding::NoneListed
            };
        };
        if session.marked || self.marked.contains(&session.bound) {
            return Finding::Refused;
        }
        if self.others.contains(&(session.bound, key.to_owned())) {
            return Finding::Gone;
        }
        named
            .find(|item| item.id == session.bound)
            .map_or(Finding::Gone, |item| Finding::At {
                path: item.path.clone(),
                id: item.id,
                from: session.from,
            })
    }

    /// A file that a judgement refused, read under the name of the session `key`: marked where the
    /// person or the system owns it, and each session that is bound to it is marked.
    fn refuse(&mut self, id: Id, key: &str, own: bool) {
        self.refused.insert((id, key.to_owned()));
        if own {
            self.marked.insert(id);
        }
        for session in self.sessions.values_mut() {
            if session.bound == id {
                session.marked = true;
            }
        }
    }
}
