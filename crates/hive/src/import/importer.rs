//! The importer of transcripts: the part of the daemon that follows the transcripts of the folders
//! on its list and hands what was appended to them to the adapter of their harness.
//!
//! At its start the importer reads the last progress of each transcript from the log
//! ([`Progressed`]). On each tick it reads the list of folders ([`folders`]), and looks at each
//! listed folder through handles ([`walk::listed`]): the folder is judged on its handle and its way
//! by its path, and each folder under it on the handle that lists it. Every listed folder is walked
//! before any transcript is read. Then it reads each transcript that it found, once in the tick:
//!
//! - what was appended in whole lines goes to the adapter in parts, each within the caps of a part
//!   ([`follow`], The size of a part), with the resume of the part before, and the events that the
//!   adapter gives for a part are appended in one batch ([`Keep::take`]);
//! - a file that was cut or replaced is read again from its start, with the resume that the
//!   adapter gives for that ([`Importer::start`]), so that its keyed events come again under their
//!   ids and no event with a made id comes twice;
//! - a file that is gone keeps its progress: a file renamed and renamed back goes on where it was.
//!
//! # The progress in the log
//!
//! The importer writes the event `import.progressed` of a transcript only where its position
//! moved, and then at most once in [`PROGRESS_TICKS`] ticks, a minute, in the batch of a part or
//! alone; at its stop it writes every progress that waits ([`Importer::stop`]). A part whose
//! events hold one of a made id, which a second reading would write again under another id,
//! carries its progress in its batch whatever the time, so that the progress in the log never lies
//! before such a part. So a start after a stop goes on from where the import stood, and a start
//! after a crash reads again at most a minute of lines of each transcript, whose events all have
//! keyed ids, which the store holds once. The events of the kind grow with the minutes in which a
//! transcript grew, not with its parts.
//!
//! # Which file is a transcript's
//!
//! A transcript is known by its key, the harness's id of its session and of its worker. A file is a
//! candidate by its name in the harness's form ([`hive_claude::transcript::file`]), and it is the
//! transcript of the session that its lines name: its first whole line that names a session must
//! name the session of its name ([`file::names_its_own`]), and a file whose lines name another
//! session is passed over from that part on and said once. No name alone changes what the importer
//! keeps.
//!
//! The importer binds each session to one file, known by the identity that the system gives it,
//! and follows that file wherever a tick finds it, under the name of any transcript, and reads it
//! where it bears a name of its session, so a rename or a move within a volume changes nothing,
//! and two names of one file are one file. Another file of the same session is passed over and
//! said once, and the bound file is read on.
//! Where a tick does not find the bound file, another file of the session takes the session over:
//! the files of the session are tried, the one at the path where the bound file was last found
//! first and then the others in the order of the walk, the folders in the order of the list. Each
//! is read from its start, over its first part at most, for its first line that names a session,
//! judged as a read is, and the first whose line names its own session is chosen. It is read by
//! the rule of the follower: on from the progress of the session where it begins as the file read
//! before did and is no shorter, and again from its start otherwise. A session that no tick bound
//! is bound to the first file of it so chosen. The binding moves to the chosen file with its read,
//! so a tick that the store stops before that read leaves it where it was, and the file that a
//! session leaves is marked. The bindings are kept in the home with the marks.
//!
//! The importer reads at most [`PARTS_MOST`] parts of one file on one tick, so that a long history
//! is read over several ticks while the other files go on. A refusal of the keeper, a busy queue or
//! a stopping store, ends the tick, and the next one tries again from what the importer holds.
//!
//! A file that did not grow costs a tick no read: its head is read on one tick in [`HEAD_TICKS`],
//! each transcript on a tick of its own among them, so that a file replaced by another of the same
//! length is read again within a minute.
//!
//! The judgements keep the answer of their look over the accounts of the user database for
//! [`PROGRESS_TICKS`] ticks ([`folders::Looks`]), so that a tick makes no look for each folder.
//!
//! # The read
//!
//! The walk gives each transcript with its identity and its length. A transcript whose length did
//! not change, and whose head is not due, is not opened again, and not judged. Any other is opened
//! again as itself, its folder by its path and the file relative to that folder ([`Handle::at`]),
//! and read only where the handle holds the file that the walk found, by its identity: a name that
//! another file took since the walk is not read on that tick. The handle is judged by the rule of a
//! transcript before its first read and again after each read, and a read that a judgement after it
//! refuses is dropped, not handed on: no judgement and read are apart. A transcript that a
//! judgement refuses is passed over on that tick and said once, as the walk says a folder that it
//! refuses.
//!
//! # What a refusal marks
//!
//! The importer keeps one memory in a file of the home beside the list of folders: the file that
//! each session is bound to, and the marks, each by the identity of a file or a folder and never
//! by a path, kept across a stop and a start. A mark is set, where the user or the system owns the
//! object, on a folder that a tick refuses and on a listed folder refused whole; on a file that a
//! judgement at a read refuses; and on the file that a session leaves for another. What another
//! account owns is never marked, so it cannot grow the memory. A session is marked whose bound
//! file a judgement refuses, or whose bound file lay, where a tick last found it, under a folder
//! that a tick refuses. The walk comes first: where it finds the bound file of a session, the
//! folders above it are those of this tick, so a file that the user moved out of a folder before a
//! tick saw the folder refused is not marked by it, and a copy, which is another file, leaves the
//! session under the folder.
//!
//! A folder that the system does not let the user open to list it, by its mode or by an entry of
//! its DACL, is refused and marked as any refused folder is, where a look at it reads the user or
//! the system as its owner, so that no grant hides behind a denied listing. Where its owner does
//! not read it is not marked, and where even its identity does not read, each session whose bound
//! file lay under its path is marked.
//!
//! A marked folder that a tick enters hands its mark to each file under it that the user or the
//! system owns, whatever its name, that it did not hand it to before: the walk reads the owner of
//! each file under a marked folder, and gives the files of other names there too, so a transcript
//! that another account hid by a name is marked where the user gives it its name again. The folder
//! keeps its mark while a folder under it is refused, and a pass that finds none takes it away. A
//! folder whose names do not read is not entered and keeps its mark.
//!
//! The first read of a marked file, or of the file of a marked session, reads on from the end of
//! what the file holds and takes both marks away: what was not read is passed over, said, and
//! counted in the readings skipped, and the progress is written to the log before the mark goes. So
//! what another account wrote while a judgement refused a transcript or a folder over it is never
//! read. Its costs fall on lines of the user: a line written into a file while its session is bound
//! to another file, or before its session left it and not read then, is passed over where that
//! file takes its session back; and while a folder under a marked folder stays refused, a
//! transcript that the user begins under the marked folder, or moves, copies or links into it, is
//! read on from the end of what it holds at its first read there.
//!
//! A tick whose walk changed the memory writes it before it reads any transcript; a refusal or a
//! mark that a read sets is written at once, before any later read of the tick; and any tick that
//! changed it writes it at its end. So a daemon that is killed in a tick forgets no refusal that it
//! saw. Where the memory cannot be written, the importer says so once and the tick reads nothing
//! more, and the next tick tries again.
//!
//! What the importer has to say, a folder that cannot be read or is refused, a folder under one
//! that the walk passed over, a transcript that a judgement refused, a file that cannot be followed
//! or is passed over, it says once ([`Ticked::said`]), and again only after it went right in
//! between. A folder that the walk passed over went right where a later tick of its listed folder
//! no longer passes it over: the walk entered it, or it is gone, or the walk passed over a folder
//! above it. A transcript that a judgement refused went right where a later judgement of it passes,
//! or a later tick does not find it; a tick that finds it and does not read it leaves it as it
//! stood. A listed folder that is refused, or that does not read, leaves what its ticks passed over
//! as it stood.
//!
//! # What the importer asks of the daemon
//!
//! [`Keep`] is the handle of the keeper of the store that the daemon gives its part of the importer
//! (joins J2 and J4, in the name of block B14): the bodies of the events of one kind, and one batch
//! of the events of a part with its progress. The keeper makes that progress from what the adapter
//! gave, between the adapter and the append, on the thread that appends: in the daemon the one
//! writer of the store, a thread of its own. So the importer hands it the making of the progress as
//! a function that owns what it reads ([`Progressing`]), and takes back what it made once the
//! batch is kept. [`run`] is the body of the part, which the daemon starts on a thread of its own.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_adapter::{Observed, Resume};
use hive_claude::transcript::file::{self, Of};
use serde_json::Value;
use tokio::sync::oneshot;

use super::folders;
use super::follow::{self, BOUNDS, Files, HEAD_MOST, Look, SameLength};
use super::handle::{Handle, Identity, Kind, Opened};
use super::memory::{Binding, Memory};
use super::progress::{KIND, Progress, Progressed};
use super::walk::{self, Found, Judge, Looked, Refused, Walked, What};
use crate::daemon::sources::Deadline;

/// The most parts of one file that one tick reads. A part is small, at most
/// [`follow::PART_LINES_MOST`] lines (the module doc of [`follow`], The size of a part), so a tick
/// reads many, each a batch of its own: about as many lines of the densest history, a request on
/// each line, as 16 parts of [`follow::PART_MOST`] bytes held.
pub const PARTS_MOST: usize = 170;

/// How often the importer looks at the transcripts of its folders. Telemetry carries the figures
/// of a session as they come, and the import fills in what they do not hold, so a look every five
/// seconds is soon enough.
pub const TICK: Duration = Duration::from_secs(5);

/// The ticks from one progress of a transcript in the log to the next: a minute at [`TICK`]. A
/// part that writes an event of a made id carries its progress sooner.
pub const PROGRESS_TICKS: u64 = 12;

/// The ticks from one look at the head of a transcript that did not grow to the next: a minute at
/// [`TICK`].
pub const HEAD_TICKS: u64 = 12;

/// One part of a transcript, for the adapter of its harness.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    /// The harness of the transcript.
    pub harness: &'a str,
    /// Whole lines of the transcript, each with its `\n`. Empty where the only line that was
    /// appended was too long to hand on, or where the batch holds a progress that waited alone.
    pub bytes: &'a [u8],
    /// The resume of the part before, `None` at the start of the transcript.
    pub resume: Option<&'a Resume>,
}

/// How a keeper makes the progress of a part from what the adapter gave ([`Keep::take`]): the body
/// of one event `import.progressed`, or `None` where the batch carries none. It owns what it reads,
/// so that the keeper may call it on the thread that appends.
pub type Progressing = Box<dyn FnOnce(&Observed) -> Option<Value> + Send>;

/// What the keeper made of a part through its [`Progressing`], which the importer takes on once
/// the batch is kept: the progress after the part, and its body where the batch carries it.
type Made = Arc<Mutex<Option<(Progress, Option<Value>)>>>;

/// What the importer asks of the keeper of the store (join J2, in the name of block B14).
pub trait Keep {
    /// The bodies of the events of `kind` that the log holds, in its order. The importer takes the
    /// last of each transcript, so a keeper whose store can read only those gives only those.
    fn stored(&mut self, kind: &str) -> io::Result<Vec<Value>>;

    /// Hands `part` to the adapter of its harness, as an input of the source `transcript_import`,
    /// and appends the events that the adapter gives and, where `progress` makes one from what the
    /// adapter gave, the body of one event `import.progressed`, in one batch. It calls `progress`
    /// once, after the adapter and before the append. It gives what the adapter gave once the batch
    /// is kept, and an error where it is not, in which case nothing of it is kept.
    fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed>;
}

/// What a tick did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ticked {
    /// The parts that were kept.
    pub parts: u64,
    /// The bytes that the tick read of the transcripts, through their handles.
    pub read: u64,
    /// What the importer has to say, each once.
    pub said: Vec<String>,
}

/// The importer of the transcripts of one harness.
pub struct Importer {
    /// The home, which holds the list of folders.
    home: PathBuf,
    /// The harness.
    harness: &'static str,
    /// The resume with which a file that was cut or replaced is read again, from the resume of the
    /// part read last.
    again: fn(Option<&Resume>) -> Option<Resume>,
    /// The progress of each transcript, as the log holds it and as the importer took it on since.
    progressed: Progressed,
    /// The body of the last progress of each transcript in the log, with the tick on which the
    /// importer wrote it, or `None` for one that the log held at its start.
    written: BTreeMap<String, (Value, Option<u64>)>,
    /// The one memory: the file of each session and the marks.
    memory: Memory,
    /// The memory as its file holds it.
    kept: Memory,
    /// The identities that the memory kept without the time of its birth and that no tick found yet.
    unborn: BTreeSet<Identity>,
    /// The files, each with the key of its name, whose lines named another session than their
    /// name: passed over.
    others: BTreeSet<(Identity, String)>,
    /// The files of a session that another file held on the last tick, which it passed over.
    twice: BTreeSet<PathBuf>,
    /// The files whose first part named no session when a tick tried them for their session, each
    /// with its length then: tried again where the length changed or the head is due.
    nameless: BTreeMap<Identity, u64>,
    /// The ticks so far.
    ticks: u64,
    /// What was said and has not gone right since.
    said: BTreeSet<String>,
    /// The answers of the looks over the accounts that the judgements made, which it forgets every
    /// [`PROGRESS_TICKS`] ticks.
    looks: folders::Looks,
    /// The folders and the transcripts under each listed folder that its last tick passed over.
    refused: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

impl Importer {
    /// The importer of `harness` in `home`, from the progress that the log holds. `again` is the
    /// adapter's resume for a file read again from its start, as
    /// `hive_claude::transcript::resume::again` gives it for Claude Code. A refusal of the keeper
    /// is the error.
    pub fn start(
        home: &Path,
        harness: &'static str,
        again: fn(Option<&Resume>) -> Option<Resume>,
        keep: &mut dyn Keep,
    ) -> io::Result<Self> {
        let memory = Memory::read(home, harness)?;
        let bodies = keep.stored(KIND)?;
        let progressed = Progressed::read(harness, &bodies);
        let written = progressed
            .0
            .iter()
            .map(|(key, progress)| (key.clone(), (progress.body(harness, key), None)))
            .collect();
        Ok(Self {
            home: home.to_owned(),
            harness,
            again,
            progressed,
            written,
            kept: memory.clone(),
            unborn: memory.unborn(),
            memory,
            others: BTreeSet::new(),
            twice: BTreeSet::new(),
            nameless: BTreeMap::new(),
            ticks: 0,
            said: BTreeSet::new(),
            looks: folders::Looks::default(),
            refused: BTreeMap::new(),
        })
    }

    /// The importer of the transcripts of Claude Code in `home`, from the progress that the log
    /// holds: what the daemon starts as its part (join J4).
    pub fn claude_code(home: &Path, keep: &mut dyn Keep) -> io::Result<Self> {
        Self::start(
            home,
            hive_claude::adapter::HARNESS,
            hive_claude::transcript::resume::again,
            keep,
        )
    }

    /// The progress of each transcript as the importer holds it.
    pub fn progressed(&self) -> &Progressed {
        &self.progressed
    }

    /// One look at every transcript of the folders on the list.
    pub fn tick(&mut self, keep: &mut dyn Keep) -> Ticked {
        // The answers of the looks over the accounts hold for the ticks of a minute.
        if self.ticks.is_multiple_of(PROGRESS_TICKS) {
            self.looks.forget();
        }
        // The looks are lent to the judgements of the tick, and kept for the next one.
        let looks = std::mem::take(&mut self.looks);
        let ticked = self.tick_by(keep, &looks);
        self.looks = looks;
        ticked
    }

    /// One look at every transcript of the folders on the list, by the judgement that `judge`
    /// gives: every listed folder is walked before any transcript is read.
    pub(super) fn tick_by(&mut self, keep: &mut dyn Keep, judge: &dyn Judge) -> Ticked {
        self.ticks += 1;
        let mut ticked = Ticked::default();
        let listed = match folders::listed(&self.home, self.harness) {
            Ok(listed) => {
                self.went_right("list");
                listed
            }
            Err(error) => {
                self.say(
                    &mut ticked,
                    "list",
                    format!("the list of folders to import does not read: {error}"),
                );
                return ticked;
            }
        };
        // 1. The walk of every listed folder, before any read, under the marks that the tick
        // begins with; a refused folder that the user or the system owns is marked, and so is a
        // transcript that does not open, with each session bound to it.
        let marked = self.memory.marked.clone();
        let mut walks: Vec<(PathBuf, Walked)> = Vec::new();
        // The folders that the tick refused; the folders above each folder, transcript or file
        // under a listed folder that the tick refused or did not read; and the folders that it
        // entered, each listed folder walked among them.
        let mut refused: BTreeSet<Identity> = BTreeSet::new();
        let mut refused_under: Vec<Vec<Identity>> = Vec::new();
        // The paths of the refused folders and transcripts whose identities no look read.
        let mut refused_at: Vec<PathBuf> = Vec::new();
        let mut entered: Vec<Identity> = Vec::new();
        for folder in listed {
            let topic = format!("folder {}", folder.display());
            let looked = walk::listed(&folder, judge, walk::Judged::AtTheRead, &marked);
            self.adopt(&looked);
            match looked {
                Looked::Walked { walked, .. } => {
                    self.went_right(&topic);
                    entered.extend(walked.entered.iter().copied());
                    for under in &walked.refused {
                        refused_under.push(under.above.clone());
                        match under.identity {
                            Some(identity) => {
                                refused.insert(identity);
                                if under.own {
                                    self.mark_folder(identity);
                                }
                            }
                            None => refused_at.push(under.path.clone()),
                        }
                    }
                    for under in &walked.refused_transcripts {
                        refused_under.push(under.above.clone());
                        match under.identity {
                            Some(identity) => self.refuse(identity, under.own),
                            None => refused_at.push(under.path.clone()),
                        }
                    }
                    for unread in &walked.unread {
                        refused_under.push(unread.above.clone());
                    }
                    walks.push((folder, walked));
                }
                Looked::Refused {
                    identity,
                    own,
                    error,
                } => {
                    match identity {
                        Some(identity) => {
                            refused.insert(identity);
                            if own {
                                self.mark_folder(identity);
                            }
                        }
                        None => refused_at.push(folder.clone()),
                    }
                    let line = format!(
                        "the folder {} to import is refused: {error}",
                        folder.display()
                    );
                    self.say(&mut ticked, &topic, line);
                }
                Looked::Unread(error) => {
                    let line = format!(
                        "the folder {} to import cannot be read: {error}",
                        folder.display()
                    );
                    self.say(&mut ticked, &topic, line);
                }
            }
        }
        for (_, walked) in &walks {
            for unread in &walked.unread {
                let line = format!(
                    "the file {} cannot be read: {}",
                    unread.path.display(),
                    unread.error
                );
                self.say(
                    &mut ticked,
                    &format!("unread {}", unread.path.display()),
                    line,
                );
            }
        }
        judge.walked();
        // Every transcript found, in the order of the walk, with its listed folder, its key and the
        // reader that opens it at its first read.
        let files: Vec<(usize, &Found)> = walks
            .iter()
            .enumerate()
            .flat_map(|(at, (_, walked))| walked.found.iter().map(move |found| (at, found)))
            .collect();
        let keys: Vec<String> = files.iter().map(|(_, found)| found.of.key()).collect();
        let readers: Vec<Reader<'_>> = files
            .iter()
            .map(|(_, found)| Reader::new(found, judge))
            .collect();
        let mut first: BTreeMap<Identity, usize> = BTreeMap::new();
        for (at, (_, found)) in files.iter().enumerate() {
            first.entry(found.identity).or_insert(at);
        }
        self.nameless
            .retain(|identity, _| first.contains_key(identity));
        // 2. The bound files found, under the name of any transcript: where they lie now.
        let mut holders: BTreeMap<String, usize> = BTreeMap::new();
        for (key, binding) in &mut self.memory.bindings {
            if let Some(&at) = first.get(&binding.identity) {
                binding.hint.clone_from(&files[at].1.path);
                binding.above.clone_from(&files[at].1.above);
                holders.insert(key.clone(), at);
            }
        }
        // 3. The marks of the folders: a session whose bound file lay under a folder that the tick
        // refused is marked, and a marked folder that the walk entered hands its mark to each file
        // found under it that the user or the system owns and that it did not hand it to before.
        // It keeps its mark while anything under it was refused or not read.
        // A refused folder or transcript whose identity no look read marks each session whose
        // bound file lay at or under its path.
        for binding in self.memory.bindings.values_mut() {
            if binding.above.iter().any(|folder| refused.contains(folder))
                || refused_at.iter().any(|path| binding.hint.starts_with(path))
            {
                binding.marked = true;
            }
        }
        let under: Vec<(Identity, &[Identity], bool)> = walks
            .iter()
            .flat_map(|(_, walked)| {
                let found = walked.found.iter().map(|found| {
                    (
                        found.identity,
                        found.above.as_slice(),
                        found.own == Some(true),
                    )
                });
                let others = walked
                    .others
                    .iter()
                    .map(|other| (other.identity, other.above.as_slice(), other.own));
                found.chain(others)
            })
            .collect();
        for folder in entered {
            if !self.memory.marked.contains(&folder) {
                continue;
            }
            let handed = self.memory.handed.entry(folder).or_default();
            for &(identity, above, own) in &under {
                if own && above.contains(&folder) && handed.insert(identity) {
                    self.memory.marked.insert(identity);
                }
            }
            if !refused_under.iter().any(|above| above.contains(&folder)) {
                self.memory.marked.remove(&folder);
                self.memory.handed.remove(&folder);
            }
        }
        // The marks are kept before any transcript is read: where they cannot be, the tick reads
        // nothing.
        let mut stalled = !self.write_memory(&mut ticked);
        // 4. The bindings.
        let located: BTreeSet<String> = holders.keys().cloned().collect();
        let chosen = if stalled {
            BTreeMap::new()
        } else if let Some(chosen) = self.choose(&files, &keys, &readers, &located, &mut ticked) {
            chosen
        } else {
            stalled = true;
            BTreeMap::new()
        };
        holders.extend(chosen.iter().map(|(key, at)| (key.clone(), *at)));
        // Another file of a session that a file holds is passed over, and said once.
        let mut twice: BTreeSet<PathBuf> = BTreeSet::new();
        for ((_, found), key) in files.iter().zip(&keys) {
            let Some(&holder) = holders.get(key) else {
                continue;
            };
            let holder = files[holder].1;
            if holder.identity == found.identity {
                continue;
            }
            let line = format!(
                "the transcript {key} at {} is passed over: the file at {} holds the transcript of the same session",
                found.path.display(),
                holder.path.display()
            );
            self.say(
                &mut ticked,
                &format!("twice {}", found.path.display()),
                line,
            );
            twice.insert(found.path.clone());
        }
        for passed in std::mem::replace(&mut self.twice, twice.clone()) {
            if !twice.contains(&passed) {
                self.went_right(&format!("twice {}", passed.display()));
            }
        }
        // 5. The reads, in the order of the walk: the bound file of each session that a tick found
        // under a name of its session, and each file chosen, once for each file. A marked file, or
        // the file of a marked session, is read on from its end. A refusal or a mark that a read
        // sets is kept at once, before any later read of the tick, and where it cannot be kept the
        // tick reads nothing more.
        let mut done: BTreeSet<Identity> = BTreeSet::new();
        let mut stopped = None;
        for (at, ((_, found), key)) in files.iter().zip(&keys).enumerate() {
            if stalled {
                break;
            }
            let taken = chosen.get(key) == Some(&at);
            let bound = located.contains(key)
                && self
                    .memory
                    .bindings
                    .get(key)
                    .is_some_and(|binding| binding.identity == found.identity);
            if !(taken || bound)
                || self.others.contains(&(found.identity, key.clone()))
                || !done.insert(found.identity)
            {
                continue;
            }
            let left = self.memory.bindings.get(key).map(|left| left.identity);
            let marked = self
                .memory
                .bindings
                .get(key)
                .is_some_and(|left| left.marked)
                || self.memory.marked.contains(&found.identity);
            let (through, followed) = if marked {
                self.take_back(&readers[at], keep, found, key, &mut ticked)
            } else {
                self.follow(&readers[at], keep, found, key, taken, &mut ticked)
            };
            let refused = readers[at].own.get();
            if let Some(own) = refused {
                self.refuse(found.identity, own);
            }
            let mut left_marked = false;
            if through {
                if marked {
                    self.memory.marked.remove(&found.identity);
                }
                // The file that the session leaves is marked: where it takes its session back, it
                // is read on from its end.
                if let Some(left) = left.filter(|left| *left != found.identity) {
                    left_marked = self.memory.marked.insert(left);
                }
                // A read that a judgement refused after a part that it kept keeps the session
                // marked.
                self.memory.bindings.insert(
                    key.clone(),
                    Binding {
                        identity: found.identity,
                        hint: found.path.clone(),
                        above: found.above.clone(),
                        marked: refused.is_some(),
                    },
                );
            }
            if (refused.is_some() || left_marked) && !self.write_memory(&mut ticked) {
                stalled = true;
            }
            if let Err(error) = followed {
                stopped = Some(error);
                break;
            }
        }
        // What the judgements of the reads refused, by listed folder. A transcript refused before
        // that this tick found and did not judge stays refused.
        let mut refused_now: Vec<Vec<Refused>> = walks.iter().map(|_| Vec::new()).collect();
        let mut unjudged: Vec<Vec<PathBuf>> = walks.iter().map(|_| Vec::new()).collect();
        for ((at, found), reader) in files.iter().zip(&readers) {
            ticked.read = ticked.read.saturating_add(reader.read.get());
            if let Some(error) = reader.refused.take() {
                refused_now[*at].push(Refused {
                    path: found.path.clone(),
                    identity: Some(found.identity),
                    above: found.above.clone(),
                    own: reader.own.get().unwrap_or(true),
                    error,
                });
            } else if reader.handle.borrow().is_none()
                && self
                    .refused
                    .get(&walks[*at].0)
                    .is_some_and(|before| before.contains(&found.path))
            {
                unjudged[*at].push(found.path.clone());
            }
        }
        drop(readers);
        drop(files);
        for ((folder, walked), (mut transcripts, unjudged)) in
            walks.into_iter().zip(refused_now.into_iter().zip(unjudged))
        {
            transcripts.extend(walked.refused_transcripts);
            self.said_refused(&mut ticked, &folder, walked.refused, transcripts, unjudged);
        }
        self.write_memory(&mut ticked);
        if let Some(error) = stopped {
            let line = format!("the store did not take a part of an import: {error}");
            self.say(&mut ticked, "keep", line);
            return ticked;
        }
        self.went_right("keep");
        ticked
    }

    /// Gives each identity that the memory kept without the time of its birth that time, where
    /// `looked` found its file or folder.
    fn adopt(&mut self, looked: &Looked) {
        if self.unborn.is_empty() {
            return;
        }
        for identity in looked.identities() {
            if identity.born.is_some() && self.unborn.remove(&identity.unborn()) {
                self.memory.adopt(identity.unborn(), identity);
            }
        }
    }

    /// A folder that a tick refused, which the user or the system owns: marked anew, so that its
    /// next pass hands its mark to every file under it again.
    fn mark_folder(&mut self, folder: Identity) {
        self.memory.marked.insert(folder);
        self.memory.handed.remove(&folder);
    }

    /// A file that a judgement at a read refused: marked where the user or the system owns it, and
    /// each session that is bound to it is marked.
    fn refuse(&mut self, file: Identity, own: bool) {
        if own {
            self.memory.marked.insert(file);
        }
        for binding in self.memory.bindings.values_mut() {
            if binding.identity == file {
                binding.marked = true;
            }
        }
    }

    /// Writes the memory to its file where it changed since it was last written. Whether its file
    /// holds it after the call: where it cannot be written the importer says so once, the tick
    /// reads nothing more, and the next tick tries again.
    fn write_memory(&mut self, ticked: &mut Ticked) -> bool {
        if self.memory == self.kept {
            return true;
        }
        match self.memory.write(&self.home, self.harness) {
            Ok(()) => {
                self.kept = self.memory.clone();
                self.went_right("memory");
                true
            }
            Err(error) => {
                let line = format!(
                    "the memory of the import cannot be written, and no transcript is read until it is: {error}"
                );
                self.say(ticked, "memory", line);
                false
            }
        }
    }

    /// The file of each session whose bound file this tick did not find, of `found`, by its index
    /// among `files`, whose keys are `keys` and whose readers are `readers`. The files of the
    /// session are tried, the one at the path of its binding first and then the others in the order
    /// of the walk, each with a byte once: each is read for its first line that names a session,
    /// judged as a read is. One whose first part named no session when it was last tried, and whose
    /// length did not change since, is tried again only on the tick of its key among the ticks of
    /// a minute, as the head of a file is read. A refused file is marked and passed, one whose line names another
    /// session is passed over and remembered as such, and the first whose line names its own
    /// session is chosen. A refusal is kept at once, and `None` where it cannot be: the tick reads
    /// nothing more.
    fn choose(
        &mut self,
        files: &[(usize, &Found)],
        keys: &[String],
        readers: &[Reader<'_>],
        found: &BTreeSet<String>,
        ticked: &mut Ticked,
    ) -> Option<BTreeMap<String, usize>> {
        let mut order: Vec<&String> = Vec::new();
        let mut of: BTreeMap<&String, Vec<usize>> = BTreeMap::new();
        for (at, key) in keys.iter().enumerate() {
            if found.contains(key) {
                continue;
            }
            let files_of = of.entry(key).or_default();
            if files_of.is_empty() {
                order.push(key);
            }
            files_of.push(at);
        }
        let mut chosen = BTreeMap::new();
        for key in order {
            let mut candidates = of.remove(key).unwrap_or_default();
            let hint = self.memory.bindings.get(key).map(|binding| &binding.hint);
            if let Some(hinted) = candidates
                .iter()
                .position(|&at| Some(&files[at].1.path) == hint)
            {
                let hinted = candidates.remove(hinted);
                candidates.insert(0, hinted);
            }
            let mut tried: BTreeSet<Identity> = BTreeSet::new();
            for at in candidates {
                let file = files[at].1;
                if file.length == 0
                    || self.others.contains(&(file.identity, key.clone()))
                    || !tried.insert(file.identity)
                {
                    continue;
                }
                // A file whose first part named no session is tried again where its length
                // changed, or on the tick of its key among the ticks of a minute.
                if self.nameless.get(&file.identity) == Some(&file.length)
                    && !(self.ticks + spread(key)).is_multiple_of(HEAD_TICKS)
                {
                    continue;
                }
                self.nameless.remove(&file.identity);
                match named(&readers[at], &file.of) {
                    Ok(Some(true)) => {
                        chosen.insert(key.clone(), at);
                        break;
                    }
                    Ok(Some(false)) => self.said_others(ticked, file, key),
                    Ok(None) => {
                        self.nameless.insert(file.identity, file.length);
                    }
                    // A refusal is said with the folders that the tick passed over, and a file
                    // that went is passed.
                    Err(_) if readers[at].refused.borrow().is_some() => {
                        self.refuse(file.identity, readers[at].own.get().unwrap_or(true));
                        if !self.write_memory(ticked) {
                            return None;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => {
                        let line = format!("the transcript {key} cannot be followed: {error}");
                        self.say(ticked, &format!("transcript {key}"), line);
                    }
                }
            }
        }
        Some(chosen)
    }

    /// Writes every progress that waits, as the importer stops: the progress of each transcript
    /// whose position moved since its last progress in the log; a refusal of the keeper ends that.
    pub fn stop(&mut self, keep: &mut dyn Keep) -> Ticked {
        let mut ticked = Ticked::default();
        self.write_memory(&mut ticked);
        let keys: Vec<String> = self.progressed.0.keys().cloned().collect();
        for key in keys {
            if let Err(error) = self.write_waiting(keep, &key, true) {
                let line = format!("the store did not take the progress of an import: {error}");
                self.say(&mut ticked, "keep", line);
                break;
            }
        }
        ticked
    }

    /// Reads on the transcript of `key` that `files` reads from the end of what it holds, as the
    /// first read of a marked file or of the file of a marked session: what was not read before its
    /// end is passed over and counted in the readings skipped of its progress, said once, and its
    /// progress is written at once, so that a start after a stop reads none of it either. A file
    /// that is shorter than what was read, or whose first line is not the head that was kept, was
    /// cut or replaced: all of it is passed over, with the resume of a reading again from its
    /// start. A file that does not end at the end of a line waits, read on no tick until a tick
    /// finds it so, so that no line that another account began is read; so does a file that is gone
    /// or does not read. Whether the read went through, and the refusal of the keeper as the error.
    fn take_back(
        &mut self,
        files: &Reader<'_>,
        keep: &mut dyn Keep,
        transcript: &Found,
        key: &str,
        ticked: &mut Ticked,
    ) -> (bool, io::Result<()>) {
        let path = &transcript.path;
        let length = transcript.length;
        let head = if length == 0 {
            None
        } else {
            match files.read_at(path, length - 1, 1) {
                Ok(last) if last == b"\n" => {}
                _ => return (false, Ok(())),
            }
            let Ok(first) = files.read_at(path, 0, BOUNDS.head) else {
                return (false, Ok(()));
            };
            follow::Head::of(&first, BOUNDS.head)
        };
        let before = self.progressed.0.get(key).cloned().unwrap_or_default();
        let mut progress = before.clone();
        let kept = &progress.followed;
        if length < kept.read || (kept.read > 0 && kept.head != head) {
            progress = Progress {
                resume: (self.again)(progress.resume.as_ref()),
                ..Progress::default()
            };
        }
        let from = progress.followed.read;
        let Some(lines) = lines_between(files, path, from, length) else {
            return (false, Ok(()));
        };
        progress.followed = follow::Followed {
            read: length,
            head,
            scanned: None,
        };
        progress.skipped = progress.skipped.saturating_add(lines);
        let passed = length - from;
        self.progressed.0.insert(key.to_owned(), progress);
        if let Err(error) = self.write_waiting(keep, key, true) {
            // A progress that the log did not take is not the importer's either: the mark stays.
            self.progressed.0.insert(key.to_owned(), before);
            return (false, Err(error));
        }
        if passed > 0 {
            let line = format!(
                "the transcript {key} at {} is read on from its end, {}, as a judgement refused it or a folder that held it since it was last read, and what was not read before its end, {}, {}, is passed over",
                path.display(),
                counted(length, "byte", "bytes"),
                counted(passed, "byte", "bytes"),
                counted(lines, "line", "lines")
            );
            let topic = format!("back {}", path.display());
            self.say(ticked, &topic, line);
            self.went_right(&topic);
        }
        (true, Ok(()))
    }

    /// Reads on one transcript through `files`, up to [`PARTS_MOST`] parts, and writes its
    /// progress where it is due: the transcript of `key` that the session is bound to, or the file
    /// that takes it, where `taken` says so, whose head is held to the head of the file read
    /// before. Whether the read went through, so that the session is bound to the file, and the
    /// refusal of the keeper as the error.
    fn follow(
        &mut self,
        files: &Reader<'_>,
        keep: &mut dyn Keep,
        transcript: &Found,
        key: &str,
        taken: bool,
        ticked: &mut Ticked,
    ) -> (bool, io::Result<()>) {
        let other = (transcript.identity, key.to_owned());
        if self.others.contains(&other) {
            return (false, Ok(()));
        }
        let harness = self.harness;
        let mut progress = self.progressed.0.get(key).cloned().unwrap_or_default();
        // The progress after the last part kept.
        let mut last_kept = progress.clone();
        let mut kept_parts = 0;
        let (mut gone, mut failed) = (false, false);
        let topic = format!("transcript {key}");
        let same = if taken || (self.ticks + spread(key)).is_multiple_of(HEAD_TICKS) {
            SameLength::ReadHead
        } else {
            SameLength::Trust
        };
        let mut parts = 0;
        let kept = loop {
            if parts == PARTS_MOST {
                break Ok(());
            }
            match follow::look_as(files, &transcript.path, &progress.followed, BOUNDS, same) {
                Ok(look @ (Look::Same | Look::Gone)) => {
                    gone = matches!(look, Look::Gone);
                    self.went_right(&topic);
                    break Ok(());
                }
                Ok(Look::Scanned { then }) => {
                    // A line with no end yet: the scan goes on from here at the next tick.
                    self.went_right(&topic);
                    progress.followed = then;
                    break Ok(());
                }
                Ok(Look::Again) => {
                    progress = Progress {
                        resume: (self.again)(progress.resume.as_ref()),
                        ..Progress::default()
                    };
                    // A look after a reading again from the start cannot read again, but a tick
                    // stays bounded whatever a look gives.
                    parts += 1;
                }
                Ok(Look::Appended {
                    bytes,
                    then,
                    passed,
                }) => {
                    if file::names_another(&transcript.of, &bytes) {
                        self.said_others(ticked, transcript, key);
                        break Ok(());
                    }
                    let lines = bytes.iter().filter(|&&byte| byte == b'\n').count();
                    let lines = u64::try_from(lines).unwrap_or(u64::MAX);
                    let part = Part {
                        harness,
                        bytes: &bytes,
                        resume: progress.resume.as_ref(),
                    };
                    let due = self.due(key);
                    let made: Made = Arc::default();
                    let making = Arc::clone(&made);
                    let (before, owned_key) = (progress.clone(), key.to_owned());
                    let taken = keep.take(
                        part,
                        Box::new(move |observed| {
                            let skipped = u64::try_from(observed.skipped.len()).unwrap_or(u64::MAX);
                            let next = Progress {
                                resume: observed.resume.clone(),
                                followed: then,
                                lines: before.lines.saturating_add(lines),
                                skipped: before
                                    .skipped
                                    .saturating_add(skipped)
                                    .saturating_add(passed),
                            };
                            // A part that writes an event of a made id carries its progress, so
                            // that no reading after a crash writes that event again.
                            let made_id =
                                observed.events.iter().any(|event| !event.id.is_derived());
                            let body = (due || made_id).then(|| next.body(harness, &owned_key));
                            *making.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some((next, body.clone()));
                            body
                        }),
                    );
                    let made = made.lock().unwrap_or_else(PoisonError::into_inner).take();
                    match (taken, made) {
                        (Ok(_), Some((next, body))) => {
                            if let Some(body) = body {
                                self.written
                                    .insert(key.to_owned(), (body, Some(self.ticks)));
                            }
                            progress = next;
                            last_kept = progress.clone();
                            kept_parts += 1;
                            parts += 1;
                            ticked.parts += 1;
                        }
                        (Ok(_), None) => {
                            break Err(io::Error::other(
                                "the keeper kept a part without asking for its progress",
                            ));
                        }
                        (Err(error), _) => break Err(error),
                    }
                }
                Err(error) => {
                    failed = true;
                    // A refusal of a judgement is said with the folders that the tick passed over.
                    if files.refused.borrow().is_none() {
                        let line = format!("the transcript {key} cannot be followed: {error}");
                        self.say(ticked, &topic, line);
                    }
                    break Ok(());
                }
            }
        };
        // A read goes through where it kept a part, or where it ended clean: not where a judgement
        // refused it, its lines named another session, the file went, it could not be read, or the
        // keeper refused its first part. A read that did not end clean moves the progress no
        // further than its last part kept.
        let passed_over = files.refused.borrow().is_some() || self.others.contains(&other);
        let clean = !passed_over && kept.is_ok() && !gone && !failed;
        if clean {
            self.progressed.0.insert(key.to_owned(), progress);
        } else if kept_parts > 0 {
            self.progressed.0.insert(key.to_owned(), last_kept);
        }
        let through = clean || kept_parts > 0;
        let written = match kept {
            Ok(()) => self.write_waiting(keep, key, false),
            Err(error) => Err(error),
        };
        (through, written)
    }

    /// Says once that the file of `transcript`, of `key` by its name, names another session in its
    /// lines, and passes it over.
    fn said_others(&mut self, ticked: &mut Ticked, transcript: &Found, key: &str) {
        self.others.insert((transcript.identity, key.to_owned()));
        let line = format!(
            "the transcript {key} at {} names another session in its lines than in its name: it is passed over",
            transcript.path.display()
        );
        self.say(
            ticked,
            &format!("others {}", transcript.path.display()),
            line,
        );
    }

    /// Whether the progress of `key` may be written now: it never was by this importer, or the
    /// last was [`PROGRESS_TICKS`] ticks ago or more.
    fn due(&self, key: &str) -> bool {
        match self.written.get(key) {
            None | Some((_, None)) => true,
            Some((_, Some(tick))) => self.ticks.saturating_sub(*tick) >= PROGRESS_TICKS,
        }
    }

    /// Writes the progress of `key` alone where its position moved since its last progress in the
    /// log, and where it is due or the importer stops.
    fn write_waiting(&mut self, keep: &mut dyn Keep, key: &str, stopping: bool) -> io::Result<()> {
        let Some(progress) = self.progressed.0.get(key) else {
            return Ok(());
        };
        let body = progress.body(self.harness, key);
        if self
            .written
            .get(key)
            .is_some_and(|(written, _)| *written == body)
        {
            return Ok(());
        }
        if !stopping && !self.due(key) {
            return Ok(());
        }
        let part = Part {
            harness: self.harness,
            bytes: &[],
            resume: progress.resume.as_ref(),
        };
        let carried = body.clone();
        keep.take(part, Box::new(move |_| Some(carried)))?;
        self.written
            .insert(key.to_owned(), (body, Some(self.ticks)));
        Ok(())
    }

    /// Says once each folder under the listed folder `folder` that its walk passed over, and each
    /// transcript under it that a judgement refused, until a tick of `folder` no longer passes it
    /// over: the walk entered the folder, a judgement passed the transcript, or it is gone, or the
    /// walk passed over a folder above it. A transcript refused before that the tick found and did
    /// not judge, of `unjudged`, stays as it stood.
    fn said_refused(
        &mut self,
        ticked: &mut Ticked,
        folder: &Path,
        refused: Vec<Refused>,
        transcripts: Vec<Refused>,
        unjudged: Vec<PathBuf>,
    ) {
        let now: BTreeSet<PathBuf> = refused
            .iter()
            .chain(&transcripts)
            .map(|under| under.path.clone())
            .chain(unjudged)
            .collect();
        let before = self.refused.remove(folder).unwrap_or_default();
        for entered in before.difference(&now) {
            self.went_right(&format!("under {}", entered.display()));
        }
        for under in refused {
            let line = format!(
                "the folder {} under the folder {} to import is passed over, with everything under it: {}",
                under.path.display(),
                folder.display(),
                under.error
            );
            self.say(ticked, &format!("under {}", under.path.display()), line);
        }
        for transcript in transcripts {
            let line = format!(
                "the transcript {} under the folder {} to import is passed over: {}",
                transcript.path.display(),
                folder.display(),
                transcript.error
            );
            self.say(
                ticked,
                &format!("under {}", transcript.path.display()),
                line,
            );
        }
        if !now.is_empty() {
            self.refused.insert(folder.to_owned(), now);
        }
    }

    /// Says `line` once for `topic`, until the topic goes right.
    fn say(&mut self, ticked: &mut Ticked, topic: &str, line: String) {
        if self.said.insert(topic.to_owned()) {
            ticked.said.push(line);
        }
    }

    /// The topic went right: what goes wrong with it next is said again.
    fn went_right(&mut self, topic: &str) {
        self.said.remove(topic);
    }
}

/// Whether the first whole line of the transcript that `reader` reads that names a session names
/// the session of its name, `of`, read from its start through its judged handle
/// ([`file::names_its_own`]): over its first [`HEAD_MOST`] bytes, and over its first part where
/// those hold no such line. `None` where its first part holds none.
fn named(reader: &Reader<'_>, of: &Of) -> io::Result<Option<bool>> {
    let path = &reader.found.path;
    let head = reader.read_at(path, 0, HEAD_MOST)?;
    if let Some(named) = file::names_its_own(of, &head) {
        return Ok(Some(named));
    }
    if head.len() < HEAD_MOST {
        return Ok(None);
    }
    let part = reader.read_at(path, 0, BOUNDS.part)?;
    Ok(file::names_its_own(of, &part))
}

/// A transcript that a walk found, as the follower reads it: its length as the walk found it, and
/// its bytes through a handle that is opened again as itself at its first read ([`Handle::at`]).
/// The handle reads only where it holds the file that the walk found, by its identity: a file that
/// is gone, or another that took its name, is gone to the follower. The handle is judged before its
/// first read and after each read, and a judgement that refuses is the error of the read, so that
/// nothing read before it is handed on.
struct Reader<'a> {
    /// The transcript.
    found: &'a Found,
    /// The judgement of its handle.
    judge: &'a dyn Judge,
    /// Its handle, once it is opened.
    handle: RefCell<Option<Handle>>,
    /// The bytes read through the handle.
    read: Cell<u64>,
    /// The refusal of a judgement of the handle, where one refused it.
    refused: RefCell<Option<io::Error>>,
    /// Whether the user or the system owns the file, read where a judgement refused it.
    own: Cell<Option<bool>>,
}

impl<'a> Reader<'a> {
    /// The reader of `found`, judged by `judge`, not opened yet.
    fn new(found: &'a Found, judge: &'a dyn Judge) -> Self {
        Self {
            found,
            judge,
            handle: RefCell::new(None),
            read: Cell::new(0),
            refused: RefCell::new(None),
            own: Cell::new(None),
        }
    }

    /// Judges `handle` as the handle that reads the transcript, before its first read or after a
    /// read as `what` says, and keeps a refusal: a judgement that does not read refuses it too.
    fn judged(&self, handle: &Handle, what: What) -> io::Result<()> {
        let judged = self.judge.judge(handle, &self.found.path, what);
        if let Err(error) = &judged {
            *self.refused.borrow_mut() = Some(io::Error::new(error.kind(), error.to_string()));
            self.own
                .set(Some(self.judge.owned(handle, &self.found.path)));
        }
        judged
    }

    /// The transcript did not open, or its identity did not read, with `error`, for a cause but
    /// that it is not there: it is refused, where a look at it finds the file that the walk found
    /// or finds nothing, with its owner where the look reads it. A look that finds another file, or
    /// none at its path, leaves it gone.
    fn unopened(&self, error: io::Error) -> io::Error {
        let path = &self.found.path;
        let looked = match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) => {
                Handle::listed(folder).and_then(|folder| folder.glimpse(name, path))
            }
            _ => return gone(),
        };
        let own = match looked {
            Ok(glimpse) if glimpse.identity == self.found.identity => glimpse.own,
            Ok(_) => return gone(),
            Err(again) if again.kind() == io::ErrorKind::NotFound => return gone(),
            Err(_) => None,
        };
        let refused = io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("the transcript does not open at its read: {error}"),
        );
        *self.refused.borrow_mut() = Some(io::Error::new(refused.kind(), refused.to_string()));
        self.own
            .set(Some(self.judge.glimpsed(path, Kind::File, own)));
        refused
    }
}

/// The error of a transcript that is gone to the follower: not there, or another file at its path.
fn gone() -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        "the file of the transcript is not the one that the walk found",
    )
}

impl Files for Reader<'_> {
    fn length(&self, _path: &Path) -> io::Result<Option<u64>> {
        Ok(Some(self.found.length))
    }

    fn read_at(&self, _path: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
        if let Some(error) = self.refused.borrow().as_ref() {
            return Err(io::Error::new(error.kind(), error.to_string()));
        }
        let mut held = self.handle.borrow_mut();
        if held.is_none() {
            // An open that fails, for any cause but that the file is not there, refuses it.
            let file = match Handle::at(&self.found.path) {
                Ok(Opened::File(file)) => file,
                Ok(_) => return Err(gone()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(error),
                Err(error) => return Err(self.unopened(error)),
            };
            let identity: Identity = match file.identity() {
                Ok(identity) => identity,
                Err(error) => return Err(self.unopened(error)),
            };
            if identity != self.found.identity {
                return Err(gone());
            }
            self.judged(&file, What::Read)?;
            *held = Some(file);
        }
        let Some(file) = held.as_ref() else {
            return Err(gone());
        };
        let bytes = file.read_at(from, most)?;
        self.read.set(
            self.read
                .get()
                .saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX)),
        );
        self.judged(file, What::After)?;
        Ok(bytes)
    }
}

/// `n` with the word for one or for many.
fn counted(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The lines that end between the bytes `from` and `to` of the file at `path` that `files` reads,
/// `None` where a read fails.
fn lines_between(files: &dyn Files, path: &Path, from: u64, to: u64) -> Option<u64> {
    let mut lines = 0_u64;
    let mut at = from;
    while at < to {
        let most = usize::try_from(to - at).map_or(BOUNDS.part, |left| left.min(BOUNDS.part));
        let part = files.read_at(path, at, most).ok()?;
        if part.is_empty() {
            break;
        }
        let ends = part.iter().filter(|&&byte| byte == b'\n').count();
        lines = lines.saturating_add(u64::try_from(ends).unwrap_or(u64::MAX));
        at = at.saturating_add(u64::try_from(part.len()).unwrap_or(u64::MAX));
    }
    Some(lines)
}

/// The tick among [`HEAD_TICKS`] on which the head of the transcript `key` is read: FNV-1a of its
/// key, so that the transcripts spread over the ticks and each keeps its own.
pub(super) fn spread(key: &str) -> u64 {
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    hash % HEAD_TICKS
}

/// The body of the importer's part of the daemon: a tick at once and then every [`TICK`], on the
/// timer of the daemon's sources, until `stop` is sent or dropped, and then the progress that
/// waits. What a tick says goes to `say`.
pub fn run(
    mut importer: Importer,
    keep: &mut dyn Keep,
    say: &dyn Fn(String),
    mut stop: oneshot::Receiver<()>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            say(format!(
                "the importer of transcripts did not start: {error}"
            ));
            return;
        }
    };
    loop {
        for line in importer.tick(keep).said {
            say(line);
        }
        let stopped = runtime.block_on(async {
            tokio::select! {
                _ = &mut stop => true,
                () = Deadline::after(TICK) => false,
            }
        });
        if stopped {
            for line in importer.stop(keep).said {
                say(line);
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::super::handle::deny_listing;
    #[cfg(target_os = "linux")]
    use super::super::handle::{given_again, in_rounds};
    #[cfg(target_os = "linux")]
    use super::folders::Users as _;
    use super::*;

    /// A keeper that takes every part and keeps the lines of each that holds lines: a progress
    /// alone is no part of them.
    #[derive(Default)]
    struct Lines(Vec<Vec<u8>>);

    impl Keep for Lines {
        fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
            Ok(Vec::new())
        }

        fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
            let observed = Observed::default();
            let _ = progress(&observed);
            if !part.bytes.is_empty() {
                self.0.push(part.bytes.to_vec());
            }
            Ok(observed)
        }
    }

    /// A line of the transcript at `path` as the harness writes each line: it names the session of
    /// the file, and `fields` follow.
    fn line(path: &Path, fields: &str) -> Vec<u8> {
        fn name(path: Option<&Path>) -> Option<&str> {
            path.and_then(Path::file_name)?.to_str()
        }
        let parent = path.parent();
        let of = file::of(
            name(Some(path)).unwrap(),
            name(parent),
            name(parent.and_then(Path::parent)),
        )
        .unwrap();
        format!("{{\"sessionId\":\"{}\"{fields}}}\n", of.session().as_str()).into_bytes()
    }

    fn no_resume(_: Option<&Resume>) -> Option<Resume> {
        None
    }

    /// D27. A listed folder that others may write into is refused and said once, and read again
    /// once it is the user's alone: the refusal marked it, so its first pass reads the transcript
    /// under it on from its end, passing over what it holds, and a later line is read. On the
    /// systems with file modes by its mode, on Windows by its DACL.
    #[test]
    fn a_listed_folder_that_others_may_write_into_is_refused_and_said_once() {
        let home = Home::new("import-importer-own").unwrap();
        let projects = home.folder().join("projects");
        let session = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001.jsonl");
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        std::fs::write(&session, line(&session, "")).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let let_others_write = |others: bool| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = if others { 0o777 } else { 0o700 };
                std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            #[cfg(windows)]
            {
                use crate::daemon::home::testing::acl;
                let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
                let dacl = if others {
                    format!("{mine}(A;OICI;FW;;;BU)")
                } else {
                    mine
                };
                acl::set_dacl(&projects, &dacl);
            }
            #[cfg(not(any(unix, windows)))]
            let _ = others;
        };
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let_others_write(true);
        let ticked = importer.tick(&mut kept);
        assert_eq!(ticked.parts, 0);
        assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
        assert!(ticked.said[0].contains("is refused"), "{:?}", ticked.said);
        assert_eq!(importer.tick(&mut kept).said.len(), 0);
        let_others_write(false);
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 1),
            "{:?}",
            ticked.said
        );
        assert_eq!(ticked.said.len(), 1);
        assert!(kept.0.is_empty(), "{:?}", kept.0);
        append(&session, &line(&session, ",\"n\":1"));
        let ticked = importer.tick(&mut kept);
        assert_eq!((ticked.parts, ticked.said), (1, Vec::<String>::new()));
        assert_eq!(kept.0, [line(&session, ",\"n\":1")]);
    }

    /// D40, finding F3 of the third narrow check of B13. A folder under a listed folder that others
    /// may write into, on the systems with file modes by its mode and on Windows by its DACL, is
    /// passed over with everything under it and said once: its transcripts are not read while the
    /// folders beside it are. Once it is the user's alone each transcript under it is read on from
    /// its end, as the refusal marked the folder, and a later line is read, and refused again it is
    /// said again.
    #[test]
    fn a_folder_under_a_listed_folder_that_others_may_write_into_is_passed_over() {
        let home = Home::new("import-importer-under").unwrap();
        let projects = home.folder().join("projects");
        let under = projects.join("p-one");
        let sessions = [
            under.join("10000000-0000-4000-8000-000000000001.jsonl"),
            under
                .join("10000000-0000-4000-8000-000000000001")
                .join("subagents")
                .join("agent-a0000000000000001.jsonl"),
            projects
                .join("p-two")
                .join("20000000-0000-4000-8000-000000000002.jsonl"),
        ];
        for session in &sessions {
            std::fs::create_dir_all(session.parent().unwrap()).unwrap();
            std::fs::write(session, line(session, "")).unwrap();
        }
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let let_others_write = |others: bool| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = if others { 0o777 } else { 0o700 };
                std::fs::set_permissions(&under, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            #[cfg(windows)]
            {
                use crate::daemon::home::testing::acl;
                let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
                let dacl = if others {
                    format!("{mine}(A;OICI;FW;;;BU)")
                } else {
                    mine
                };
                acl::set_dacl(&under, &dacl);
            }
            #[cfg(not(any(unix, windows)))]
            let _ = others;
        };
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let_others_write(true);
        let ticked = importer.tick(&mut kept);
        assert_eq!(ticked.parts, 1, "the folder beside it is read");
        assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
        assert!(
            ticked.said[0].contains("is passed over, with everything under it"),
            "{:?}",
            ticked.said
        );
        assert_eq!(
            told(importer.tick(&mut kept)),
            (0, Vec::new()),
            "it is said once"
        );
        let_others_write(false);
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 2),
            "{:?}",
            ticked.said
        );
        assert_eq!(ticked.said.len(), 2);
        assert_eq!(kept.0.len(), 1, "the transcript beside it");
        for session in &sessions[..2] {
            append(session, &line(session, ",\"n\":1"));
        }
        let ticked = importer.tick(&mut kept);
        assert_eq!((ticked.parts, ticked.said), (2, Vec::<String>::new()));
        let_others_write(true);
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, ticked.said.len()),
            (0, 1),
            "{:?}",
            ticked.said
        );
    }

    /// The users of the tests of the folders under a listed folder on Linux: the user `dana`, whose
    /// primary group is `gid`, which the users `shared` share as its members, and the file system
    /// and the access ACL of each folder as the system gives them.
    #[cfg(target_os = "linux")]
    struct System {
        user: u32,
        gid: u32,
        shared: &'static [&'static str],
    }

    #[cfg(target_os = "linux")]
    impl folders::Users for System {
        fn effective(&self) -> u32 {
            self.user
        }

        fn user(&self, uid: u32) -> Option<(String, u32)> {
            (uid == self.user).then(|| ("dana".to_owned(), self.gid))
        }

        fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
            let members = self.shared.iter().map(|member| (*member).to_owned());
            (gid == self.gid).then(|| ("dana".to_owned(), members.collect()))
        }

        fn file_system(&self, place: folders::Place<'_>) -> Option<i64> {
            folders::SystemUsers.file_system(place)
        }

        fn access_acl(&self, place: folders::Place<'_>) -> Option<bool> {
            folders::SystemUsers.access_acl(place)
        }

        fn another_has_primary(&self, _gid: u32, _user: u32) -> Option<bool> {
            Some(false)
        }
    }

    /// D40, the case of the probe of the third narrow check of B13. A listed folder whose mode
    /// shows no write but its owner's, and which hands down an ACL that names a user, is the user's
    /// own; a folder that the harness makes in it with every right takes that ACL as its access
    /// ACL, which shows in the bits of its group, and the walk passes it over and its transcript is
    /// not read. Without the ACL, on the folder and on the transcript, which took it as well, the
    /// same folder is passed over where the group is shared, and read where its group is the user's
    /// private group: the transcript is read on from its end, as the refusal marked the folder,
    /// and a later line is read. The ACL is written as the extended attribute that holds it; where
    /// the file system of the temporary folder holds no ACL, the test says so and holds the shared
    /// group alone.
    #[cfg(target_os = "linux")]
    #[test]
    #[allow(
        unsafe_code,
        reason = "the calls of the system that give a folder a default ACL and take an access ACL off a folder and a file, which the standard library does not give"
    )]
    fn a_folder_under_a_listed_folder_with_an_access_acl_or_a_shared_group_is_passed_over() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt as _;
        use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-importer-under-acl").unwrap();
        let projects = home.folder().join("projects");
        std::fs::create_dir_all(&projects).unwrap();
        std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(0o755)).unwrap();
        let metadata = std::fs::metadata(&projects).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        // The ACL `user::rwx user:<the user>:rwx group::r-x mask::rwx other::r-x` in the form of
        // its attribute: its version, and then the tag, the rights and the id of each entry.
        let mut acl = 2_u32.to_le_bytes().to_vec();
        for (tag, rights, id) in [
            (0x01_u16, 7_u16, u32::MAX),
            (0x02, 7, metadata.uid()),
            (0x04, 5, u32::MAX),
            (0x10, 7, u32::MAX),
            (0x20, 5, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(rights.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let c_path = |path: &Path| CString::new(path.as_os_str().as_bytes()).unwrap();
        let listed = c_path(&projects);
        // SAFETY: both texts are ended by a zero, the value is of the length given, and each
        // outlives the call.
        let set = unsafe {
            libc::setxattr(
                listed.as_ptr(),
                c"system.posix_acl_default".as_ptr(),
                acl.as_ptr().cast(),
                acl.len(),
                0,
            )
        };
        let handed = set == 0;
        if !handed {
            let error = io::Error::last_os_error();
            assert_eq!(error.raw_os_error(), Some(libc::ENOTSUP), "{error}");
            eprintln!(
                "the file system of the temporary folder holds no ACL: no ACL is handed down"
            );
        }
        let under = projects.join("p-one");
        std::fs::DirBuilder::new()
            .mode(0o777)
            .create(&under)
            .unwrap();
        let session = under.join("10000000-0000-4000-8000-000000000001.jsonl");
        std::fs::write(&session, line(&session, "")).unwrap();
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let system = |shared: &'static [&'static str]| {
            folders::Looks::of(Box::new(System {
                user: metadata.uid(),
                gid: metadata.gid(),
                shared,
            }))
        };
        importer.looks = system(&[]);
        if handed {
            assert_eq!(
                std::fs::metadata(&under).unwrap().mode() & 0o777,
                0o775,
                "the bits of the group show the mask of the ACL"
            );
            assert_eq!(
                folders::SystemUsers.access_acl(folders::Place::Path(&under)),
                Some(true)
            );
            let ticked = importer.tick(&mut kept);
            assert_eq!(
                (ticked.parts, ticked.said.len()),
                (0, 1),
                "{:?}",
                ticked.said
            );
            assert!(
                ticked.said[0].contains("is passed over"),
                "{:?}",
                ticked.said
            );
            // The transcript took the ACL that the folder handed down as well, and a transcript
            // with an access ACL is refused a group write as a folder is: both lose it.
            for path in [&under, &session] {
                let inner = c_path(path);
                // SAFETY: both texts are ended by a zero and outlive the call.
                let removed = unsafe {
                    libc::removexattr(inner.as_ptr(), c"system.posix_acl_access".as_ptr())
                };
                assert_eq!(removed, 0, "{}", io::Error::last_os_error());
            }
        }
        std::fs::set_permissions(&under, std::fs::Permissions::from_mode(0o775)).unwrap();
        importer.looks = system(&["dana", "lee"]);
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            ticked.parts, 0,
            "a group that another user shares is refused"
        );
        assert!(kept.0.is_empty());
        importer.looks = system(&[]);
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 1),
            "{:?}",
            ticked.said
        );
        append(&session, &line(&session, ",\"n\":1"));
        let ticked = importer.tick(&mut kept);
        assert_eq!((ticked.parts, ticked.said), (1, Vec::<String>::new()));
    }

    /// The users of the test of the kept looks: the user `dana`, whose private group is `gid`,
    /// folders with no ACL on ext4, and a count of the looks over the accounts, which find no
    /// other account of the group.
    #[cfg(target_os = "linux")]
    struct Counted {
        user: u32,
        gid: u32,
        looks: std::sync::Arc<std::sync::atomic::AtomicU64>,
    }

    #[cfg(target_os = "linux")]
    impl folders::Users for Counted {
        fn effective(&self) -> u32 {
            self.user
        }

        fn user(&self, uid: u32) -> Option<(String, u32)> {
            (uid == self.user).then(|| ("dana".to_owned(), self.gid))
        }

        fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
            (gid == self.gid).then(|| ("dana".to_owned(), Vec::new()))
        }

        fn file_system(&self, _place: folders::Place<'_>) -> Option<i64> {
            folders::keeping_acls().first().copied()
        }

        fn access_acl(&self, _place: folders::Place<'_>) -> Option<bool> {
            Some(false)
        }

        fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool> {
            assert_eq!((gid, user), (self.gid, self.user));
            self.looks
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(false)
        }
    }

    /// D35, finding L2 of the second narrow check of B13. The importer keeps the answer of a look
    /// over the accounts of the user database for its group and its user for [`PROGRESS_TICKS`]
    /// ticks: two listed folders that the user's private group may write make one look on a tick,
    /// the other ticks of the minute make none, and the first tick after it looks again.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_importer_looks_over_the_accounts_once_a_minute() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        use std::sync::atomic::Ordering;

        let home = Home::new("import-importer-looks").unwrap();
        let mut owner = (0, 0);
        for (name, session) in [
            ("projects", "10000000-0000-4000-8000-000000000001"),
            ("more", "10000000-0000-4000-8000-000000000002"),
        ] {
            let folder = home.folder().join(name);
            let path = folder.join("p-one").join(format!("{session}.jsonl"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, line(&path, "")).unwrap();
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o775)).unwrap();
            assert!(folders::add(home.folder(), "claude-code", &folder).unwrap());
            let metadata = std::fs::metadata(&folder).unwrap();
            owner = (metadata.uid(), metadata.gid());
        }
        let looks = std::sync::Arc::default();
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        importer.looks = folders::Looks::of(Box::new(Counted {
            user: owner.0,
            gid: owner.1,
            looks: std::sync::Arc::clone(&looks),
        }));
        let looked = || looks.load(Ordering::Relaxed);
        let ticked = importer.tick(&mut kept);
        assert_eq!((ticked.parts, ticked.said), (2, Vec::<String>::new()));
        assert_eq!(looked(), 1, "the two folders of one group make one look");
        for _ in 1..PROGRESS_TICKS {
            assert_eq!(importer.tick(&mut kept).said, Vec::<String>::new());
        }
        assert_eq!(looked(), 1, "the other ticks of the minute make no look");
        assert_eq!(importer.tick(&mut kept).said, Vec::<String>::new());
        assert_eq!(looked(), 2, "the first tick after the minute looks again");
    }

    /// The name of the transcript of a session in the tests of the folders above a listed folder,
    /// of the transcripts that others may write and of the judgement of a read.
    const SESSION: &str = "10000000-0000-4000-8000-000000000001.jsonl";

    /// D45, the probe of finding F5 of the narrow check of the fifth round of B13, on Linux. A
    /// listed folder and a folder in it whose modes show no write but their owner's, and which hand
    /// down a default ACL that lets another account write, keep no access ACL and pass; a
    /// transcript that the harness writes in them afterwards takes that ACL as its access ACL, and
    /// the walk passes it over: the tick reads nothing of it and says so once. Without the ACL, and
    /// with a mode that lets no one else write, it is read on from its end, as the refusal marked
    /// it, and a line written then is read. The ACL is written as the extended attribute that holds
    /// it; where the file system of the temporary folder holds no ACL, the test says so and ends.
    #[cfg(target_os = "linux")]
    #[test]
    #[allow(
        unsafe_code,
        reason = "the calls of the system that give a folder a default ACL and take an access ACL off a file, which the standard library does not give"
    )]
    fn a_transcript_that_a_default_acl_lets_another_account_write_is_passed_over() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt as _;
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-importer-file-acl").unwrap();
        let projects = home.folder().join("projects");
        let project = projects.join("p-one");
        std::fs::create_dir_all(&project).unwrap();
        for folder in [&projects, &project] {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let user = std::fs::metadata(&projects).unwrap().uid();
        // The default ACL `user::rwx user:<another account>:rwx group::r-x mask::rwx other::r-x`
        // in the form of its attribute: its version, and then the tag, the rights and the id of
        // each entry.
        let mut acl = 2_u32.to_le_bytes().to_vec();
        for (tag, rights, id) in [
            (0x01_u16, 7_u16, u32::MAX),
            (0x02, 7, user.wrapping_add(1)),
            (0x04, 5, u32::MAX),
            (0x10, 7, u32::MAX),
            (0x20, 5, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(rights.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let c_path = |path: &Path| CString::new(path.as_os_str().as_bytes()).unwrap();
        for folder in [&projects, &project] {
            let path = c_path(folder);
            // SAFETY: both texts are ended by a zero, the value is of the length given, and each
            // outlives the call.
            let set = unsafe {
                libc::setxattr(
                    path.as_ptr(),
                    c"system.posix_acl_default".as_ptr(),
                    acl.as_ptr().cast(),
                    acl.len(),
                    0,
                )
            };
            if set != 0 {
                let error = io::Error::last_os_error();
                assert_eq!(error.raw_os_error(), Some(libc::ENOTSUP), "{error}");
                eprintln!("the file system of the temporary folder holds no ACL: no ACL is handed");
                return;
            }
            assert_eq!(
                folders::SystemUsers.access_acl(folders::Place::Path(folder)),
                Some(false)
            );
        }
        let session = project.join(SESSION);
        std::fs::write(&session, line(&session, "")).unwrap();
        assert_eq!(
            std::fs::metadata(&session).unwrap().mode() & 0o777,
            0o664,
            "the bits of the group show the mask of the ACL"
        );
        assert_eq!(
            folders::SystemUsers.access_acl(folders::Place::Path(&session)),
            Some(true)
        );
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let ticked = importer.tick(&mut kept);
        assert_eq!(ticked.parts, 0);
        assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
        let passed = format!(
            "the transcript {} under the folder {} to import is passed over: ",
            session.display(),
            projects.display()
        );
        assert!(ticked.said[0].starts_with(&passed), "{:?}", ticked.said);
        assert_eq!(
            told(importer.tick(&mut kept)),
            (0, Vec::new()),
            "it is said once"
        );
        let file = c_path(&session);
        // SAFETY: both texts are ended by a zero and outlive the call.
        let removed =
            unsafe { libc::removexattr(file.as_ptr(), c"system.posix_acl_access".as_ptr()) };
        assert_eq!(removed, 0, "{}", io::Error::last_os_error());
        std::fs::set_permissions(&session, std::fs::Permissions::from_mode(0o644)).unwrap();
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 1),
            "{:?}",
            ticked.said
        );
        assert!(kept.0.is_empty(), "{:?}", kept.0);
        append(&session, &line(&session, ",\"n\":1"));
        let ticked = importer.tick(&mut kept);
        assert_eq!((ticked.parts, ticked.said), (1, Vec::<String>::new()));
        assert_eq!(kept.0, [line(&session, ",\"n\":1")]);
    }

    /// D45, the probe of finding F5 of the narrow check of the fifth round of B13, on Windows. A
    /// folder whose DACL holds an ACE that lets the users of the computer write the files made in
    /// it, and applies to them alone, passes; a transcript that the harness makes in it afterwards
    /// takes that ACE, and the walk passes it over: the tick reads nothing of it and says so once.
    /// With a DACL of the user's alone it is read on from its end, as the refusal marked it, and a
    /// line written then is read.
    #[cfg(windows)]
    #[test]
    fn a_transcript_that_an_inheritable_ace_lets_another_account_write_is_passed_over() {
        use crate::daemon::home::testing::acl;

        let home = Home::new("import-importer-file-dacl").unwrap();
        let projects = home.folder().join("projects");
        let project = projects.join("p-one");
        std::fs::create_dir_all(&project).unwrap();
        let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
        acl::set_dacl(&project, &format!("{mine}(A;OIIO;FW;;;BU)"));
        folders::own(&project).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let session = project.join(SESSION);
        std::fs::write(&session, line(&session, "")).unwrap();
        let users = "S-1-5-32-545".to_owned();
        assert!(
            acl::dacl_of(&session).others.contains(&users),
            "the transcript takes the ACE"
        );
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let ticked = importer.tick(&mut kept);
        assert_eq!(ticked.parts, 0);
        assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
        let passed = format!(
            "the transcript {} under the folder {} to import is passed over: ",
            session.display(),
            projects.display()
        );
        assert!(ticked.said[0].starts_with(&passed), "{:?}", ticked.said);
        assert_eq!(
            told(importer.tick(&mut kept)),
            (0, Vec::new()),
            "it is said once"
        );
        acl::set_dacl(
            &session,
            &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text()),
        );
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 1),
            "{:?}",
            ticked.said
        );
        assert!(kept.0.is_empty(), "{:?}", kept.0);
        append(&session, &line(&session, ",\"n\":1"));
        let ticked = importer.tick(&mut kept);
        assert_eq!((ticked.parts, ticked.said), (1, Vec::<String>::new()));
        assert_eq!(kept.0, [line(&session, ",\"n\":1")]);
    }

    /// Appends `bytes` to the file at `path`, as a writer of a transcript does.
    fn append(path: &Path, bytes: &[u8]) {
        std::io::Write::write_all(
            &mut std::fs::OpenOptions::new().append(true).open(path).unwrap(),
            bytes,
        )
        .unwrap();
    }
    /// How many of the lines `said` say that a transcript was read on from its end.
    fn read_on(said: &[String]) -> usize {
        said.iter()
            .filter(|line| line.contains("is read on from its end"))
            .count()
    }

    /// What a tick kept and said, without the bytes that it read.
    fn told(ticked: Ticked) -> (u64, Vec<String>) {
        (ticked.parts, ticked.said)
    }

    /// D44, after the probe of finding F4 of the narrow check of the fifth round of B13, on Linux.
    /// A listed folder that its user alone may write, under a folder that every user may write, is
    /// refused by the judgement of its way before its walk, and the refusal names the folder above.
    /// With the sticky bit on the folder above, under which no other account moves what the user
    /// owns, the listed folder is read: the refusal marked it, so its transcript is read on from
    /// its end at its first pass, and a later line is read.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_listed_folder_under_a_folder_that_others_may_write_into_is_refused() {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};

        let home = Home::new("import-importer-above").unwrap();
        let folder = |path: &Path, mode: u32| {
            std::fs::DirBuilder::new().mode(mode).create(path).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let shared = home.folder().join("shared");
        folder(&shared, 0o777);
        let listed = shared.join("projects");
        folder(&listed, 0o700);
        folder(&listed.join("p-one"), 0o700);
        let session = listed.join("p-one").join(SESSION);
        std::fs::write(&session, line(&session, ",\"by\":\"the user\"")).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &listed).unwrap());
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let ticked = importer.tick(&mut kept);
        assert!(kept.0.is_empty(), "{:?}", kept.0);
        assert_eq!(
            told(ticked),
            (
                0,
                vec![format!(
                    "the folder {} to import is refused: the folder {} above it is refused: {}",
                    listed.display(),
                    shared.display(),
                    folders::ABOVE,
                )]
            )
        );
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o1777)).unwrap();
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 1),
            "{:?}",
            ticked.said
        );
        append(&session, &line(&session, ",\"by\":\"the user\",\"n\":2"));
        let ticked = importer.tick(&mut kept);
        assert_eq!(told(ticked), (1, Vec::new()));
        assert_eq!(kept.0, [line(&session, ",\"by\":\"the user\",\"n\":2")]);
    }

    /// A transcript is judged on the handle that reads it, at its read alone. One that another
    /// account may write and that did not grow is judged on the tick of the minute that reads its
    /// head, which reads nothing of it, and it is passed over and said once. A line written while
    /// the grant stands is not read, and the transcript is not said again. Once it is the user's
    /// own again it is read on from its end, as the refusal marked it, so that line is passed over,
    /// and a line written then is read. On the systems with file modes by its mode, on Windows by
    /// its DACL.
    #[test]
    fn a_transcript_is_judged_at_its_read_and_read_only_while_it_passes() {
        let home = Home::new("import-importer-judged").unwrap();
        let projects = home.folder().join("projects");
        let session = projects.join("p-one").join(SESSION);
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        std::fs::write(&session, line(&session, ",\"n\":1")).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let passed = format!(
            "the transcript {} under the folder {} to import is passed over: ",
            session.display(),
            projects.display()
        );
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        crate::daemon::home::testing::let_others_write(&session);
        let head = spread("10000000-0000-4000-8000-000000000001");
        let mut said = Vec::new();
        for _ in 0..HEAD_TICKS {
            let ticked = importer.tick(&mut kept);
            assert_eq!((ticked.parts, ticked.read), (0, 0));
            if !ticked.said.is_empty() {
                assert!(
                    (importer.ticks + head).is_multiple_of(HEAD_TICKS),
                    "it is judged on the tick that reads its head: {:?}",
                    ticked.said
                );
            }
            said.extend(ticked.said);
        }
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with(&passed), "{said:?}");
        append(&session, &line(&session, ",\"n\":2"));
        for _ in 0..2 {
            let ticked = importer.tick(&mut kept);
            assert_eq!(
                (ticked.parts, ticked.read, ticked.said),
                (0, 0, Vec::new()),
                "nothing is read, and it is said once"
            );
        }
        own_alone(&session);
        let ticked = importer.tick(&mut kept);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 1),
            "{:?}",
            ticked.said
        );
        append(&session, &line(&session, ",\"n\":3"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [line(&session, ",\"n\":1"), line(&session, ",\"n\":3")]
        );
    }

    /// Lets no one but the user write the file at `path`: on the systems with file modes by its
    /// mode, on Windows by its DACL.
    fn own_alone(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            acl::set_dacl(
                path,
                &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text()),
            );
        }
        #[cfg(not(any(unix, windows)))]
        let _ = path;
    }

    /// The judgement of the system, which refuses the handle that reads a transcript from its
    /// `refuse`-th judgement of a read on: the seam through which a test turns the rights of a
    /// transcript between the walk of a tick and its read, as a grant to another account made then.
    struct Turning {
        /// The judgement of the system.
        looks: folders::Looks,
        /// The judgement of a read from which it refuses.
        refuse: u32,
        /// The judgements of a read so far.
        reads: Cell<u32>,
    }

    impl Judge for Turning {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if matches!(what, What::Read | What::After) {
                self.reads.set(self.reads.get() + 1);
                if self.reads.get() >= self.refuse {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "another account may write it, as a test",
                    ));
                }
            }
            self.looks.judge(handle, path, what)
        }
    }

    /// The probe of finding K14 through the seam of the judgement. A grant to another account made
    /// between the walk of a tick and its read is seen by the judgement of the handle that reads:
    /// before the first read nothing is read, and after a read what was read is dropped. Nothing is
    /// handed on, and the transcript is passed over and said once. The refusal marks it, so a tick
    /// whose judgements pass reads it on from its end, and a line written then is read.
    #[test]
    fn a_judgement_that_turns_between_the_walk_and_the_read_hands_nothing_on() {
        for refuse in [1, 2] {
            let home = Home::new(&format!("import-importer-turns-{refuse}")).unwrap();
            let projects = home.folder().join("projects");
            let session = projects.join("p-one").join(SESSION);
            std::fs::create_dir_all(session.parent().unwrap()).unwrap();
            std::fs::write(&session, line(&session, ",\"n\":1")).unwrap();
            assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
            let mut kept = Lines::default();
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
            let judge = Turning {
                looks: folders::Looks::default(),
                refuse,
                reads: Cell::new(0),
            };
            let ticked = importer.tick_by(&mut kept, &judge);
            assert!(kept.0.is_empty(), "{:?}", kept.0);
            assert_eq!(ticked.parts, 0);
            let read = line(&session, ",\"n\":1").len() as u64;
            assert_eq!(
                ticked.read,
                if refuse == 1 { 0 } else { read },
                "{ticked:?}"
            );
            assert_eq!(
                ticked.said,
                [format!(
                    "the transcript {} under the folder {} to import is passed over: another account may write it, as a test",
                    session.display(),
                    projects.display()
                )]
            );
            // The refusal marked it: a tick whose judgements pass reads it on from its end.
            let ticked = importer.tick(&mut kept);
            assert_eq!(
                (ticked.parts, read_on(&ticked.said)),
                (0, 1),
                "{:?}",
                ticked.said
            );
            append(&session, &line(&session, ",\"n\":2"));
            assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
            assert_eq!(kept.0, [line(&session, ",\"n\":2")]);
        }
    }

    /// The judgement of the system, which does `then` once, as it judges the listed folder `at`:
    /// the seam through which a test changes a folder that the tick walked before it reads it.
    struct AtListed<'a> {
        /// The judgement of the system.
        looks: folders::Looks,
        /// The listed folder.
        at: PathBuf,
        /// What it does, until it is done.
        then: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
    }

    impl Judge for AtListed<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if what == What::Listed
                && path == self.at
                && let Some(then) = self.then.borrow_mut().take()
            {
                then();
            }
            self.looks.judge(handle, path, what)
        }
    }

    /// The probe of finding F4 at the read. A file that another account puts at the path of a
    /// transcript after the walk found the transcript, as by a swap of the folder that holds it, is
    /// not read on that tick: the handle that the read opens holds another file than the walk
    /// found. The transcript of the folder listed after it is read.
    #[test]
    fn a_file_put_at_the_path_of_a_transcript_after_the_walk_is_not_read() {
        let home = Home::new("import-importer-swapped").unwrap();
        let projects = home.folder().join("projects");
        let more = home.folder().join("more");
        let session = projects.join("p-one").join(SESSION);
        let beside = more
            .join("p-two")
            .join("20000000-0000-4000-8000-000000000002.jsonl");
        for path in [&session, &beside] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, line(path, ",\"n\":1")).unwrap();
        }
        for folder in [&projects, &more] {
            assert!(folders::add(home.folder(), "claude-code", folder).unwrap());
        }
        let swap = || {
            std::fs::rename(&session, home.folder().join("aside.jsonl")).unwrap();
            std::fs::write(&session, line(&session, ",\"by\":\"another file\"")).unwrap();
        };
        let judge = AtListed {
            looks: folders::Looks::default(),
            at: more.clone(),
            then: RefCell::new(Some(Box::new(swap))),
        };
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        let ticked = importer.tick_by(&mut kept, &judge);
        assert!(
            judge.then.borrow().is_none(),
            "the file was put in its place"
        );
        assert_eq!(told(ticked), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [line(&beside, ",\"n\":1")],
            "the transcript beside it"
        );
    }

    /// The key of the session of [`SESSION`].
    const KEY: &str = "10000000-0000-4000-8000-000000000001";

    /// The name of the file of another session.
    const OTHER: &str = "20000000-0000-4000-8000-000000000002.jsonl";

    /// What the importer says of the file at `passed`, of the session that the file at `holds`
    /// holds.
    fn twice(passed: &Path, holds: &Path) -> String {
        let key = passed.file_stem().unwrap().to_str().unwrap();
        format!(
            "the transcript {key} at {} is passed over: the file at {} holds the transcript of the same session",
            passed.display(),
            holds.display()
        )
    }

    /// A transcript of [`SESSION`] with one line, in the project folder `project` under the folder
    /// to import `projects`, and an importer of `projects` after a tick that read it.
    fn read_once(home: &Home, project: &str) -> (PathBuf, PathBuf, Lines, Importer) {
        let projects = home.folder().join("projects");
        let session = projects.join(project).join(SESSION);
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        std::fs::write(&session, line(&session, ",\"n\":1")).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        (projects, session, kept, importer)
    }

    /// The judgement of the system, which refuses the handle that reads a file of `paths` from its
    /// `from`-th judgement of a read on: a file that another account owns, as a test.
    struct Refusing {
        /// The judgement of the system.
        looks: folders::Looks,
        /// The files that it refuses.
        paths: Vec<PathBuf>,
        /// The judgement of a read of one of them from which it refuses.
        from: u32,
        /// The judgements of a read of them so far.
        reads: Cell<u32>,
    }

    impl Refusing {
        fn new(paths: Vec<PathBuf>, from: u32) -> Self {
            Self {
                looks: folders::Looks::default(),
                paths,
                from,
                reads: Cell::new(0),
            }
        }
    }

    impl Judge for Refusing {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if matches!(what, What::Read | What::After)
                && self.paths.iter().any(|refused| refused == path)
            {
                self.reads.set(self.reads.get() + 1);
                if self.reads.get() >= self.from {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "another account owns it, as a test",
                    ));
                }
            }
            self.looks.judge(handle, path, what)
        }
    }

    /// What the importer says of a transcript at `path` under the folder `projects` that the
    /// judgement of [`Refusing`] refused.
    fn refused(path: &Path, projects: &Path) -> String {
        format!(
            "the transcript {} under the folder {} to import is passed over: another account owns it, as a test",
            path.display(),
            projects.display()
        )
    }

    /// The key comes from the lines. A file whose lines name no session yet, as a first line of
    /// the history of the files of a session, is not read, and it is read from its start once a
    /// line names its session.
    #[test]
    fn a_file_is_read_once_a_line_names_its_session() {
        let home = Home::new("import-importer-unnamed").unwrap();
        let projects = home.folder().join("projects");
        let session = projects.join("p-one").join(SESSION);
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        let history = b"{\"type\":\"file-history-snapshot\"}\n";
        std::fs::write(&session, history).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        assert_eq!(told(importer.tick(&mut kept)), (0, Vec::new()));
        append(&session, &line(&session, ",\"n\":1"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [[&history[..], &line(&session, ",\"n\":1")].concat()]
        );
    }

    /// A backup copy of a project folder, which lies before it in the order of the walk, is passed
    /// over and said once, and the file that the session is bound to is read on: no line is lost.
    #[test]
    fn a_backup_copy_of_a_project_folder_is_passed_over_and_the_bound_file_read_on() {
        let home = Home::new("import-importer-backup").unwrap();
        let (projects, session, mut kept, mut importer) = read_once(&home, "p-one");
        let copy = projects.join("backup").join(SESSION);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&session, &copy).unwrap();
        append(&session, &line(&session, ",\"n\":2"));
        assert_eq!(
            told(importer.tick(&mut kept)),
            (1, vec![twice(&copy, &session)])
        );
        append(&session, &line(&session, ",\"n\":3"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [1, 2, 3].map(|n| line(&session, &format!(",\"n\":{n}")))
        );
    }

    /// Two files of the person swapped under each other's names: the lines say which session each
    /// is, and a file under the name of another session is not read, so neither is read and each
    /// is said once. Swapped back, each is read on with what it took meanwhile, under its own key,
    /// and swapped again, each is said again.
    #[test]
    fn two_files_of_the_person_swapped_under_each_others_names_are_not_read() {
        let home = Home::new("import-importer-swapped-names").unwrap();
        let projects = home.folder().join("projects");
        let one = projects.join("p-one").join(SESSION);
        let two = projects.join("p-one").join(OTHER);
        std::fs::create_dir_all(one.parent().unwrap()).unwrap();
        for path in [&one, &two] {
            std::fs::write(path, line(path, ",\"n\":1")).unwrap();
        }
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        assert_eq!(told(importer.tick(&mut kept)), (2, Vec::new()));
        let aside = home.folder().join("aside.jsonl");
        let swap = || {
            std::fs::rename(&one, &aside).unwrap();
            std::fs::rename(&two, &one).unwrap();
            std::fs::rename(&aside, &two).unwrap();
        };
        swap();
        // The file at the name of the first session is the file of the second, and its lines say
        // so.
        append(&one, &line(&two, ",\"n\":2"));
        append(&two, &line(&one, ",\"n\":2"));
        assert_eq!(
            told(importer.tick(&mut kept)),
            (0, vec![twice(&one, &two), twice(&two, &one)])
        );
        assert_eq!(told(importer.tick(&mut kept)), (0, Vec::new()));
        swap();
        assert_eq!(told(importer.tick(&mut kept)), (2, Vec::new()));
        assert_eq!(
            kept.0[2..],
            [line(&one, ",\"n\":2"), line(&two, ",\"n\":2")]
        );
        swap();
        assert_eq!(
            told(importer.tick(&mut kept)),
            (0, vec![twice(&one, &two), twice(&two, &one)])
        );
    }

    /// A hard link is one file: the session is read once through whichever name the walk finds
    /// first, nothing is said of the other name, and the file is read on after either name goes.
    #[test]
    fn a_hard_link_of_a_transcript_is_one_file() {
        let home = Home::new("import-importer-hard-link").unwrap();
        let (projects, session, mut kept, mut importer) = read_once(&home, "p-one");
        let link = projects.join("a-link").join(SESSION);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::fs::hard_link(&session, &link).unwrap();
        append(&session, &line(&session, ",\"n\":2"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        std::fs::remove_file(&link).unwrap();
        append(&session, &line(&session, ",\"n\":3"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [1, 2, 3].map(|n| line(&session, &format!(",\"n\":{n}")))
        );
    }

    /// A file of another account with the key of a session of the person, before the person's file
    /// in the order of the walk, is never bound: it is refused and passed over, and every line of
    /// the person's file is read while it stays.
    #[test]
    fn a_planted_file_of_another_account_keeps_no_line_of_the_session_from_being_read() {
        let home = Home::new("import-importer-planted").unwrap();
        let projects = home.folder().join("projects");
        let planted = projects.join("a-planted").join(SESSION);
        let session = projects.join("p-one").join(SESSION);
        for path in [&planted, &session] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, line(path, ",\"n\":1")).unwrap();
        }
        assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
        let judge = Refusing::new(vec![planted.clone()], 1);
        let mut kept = Lines::default();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
        assert_eq!(
            told(importer.tick_by(&mut kept, &judge)),
            (
                1,
                vec![twice(&planted, &session), refused(&planted, &projects)]
            )
        );
        append(&session, &line(&session, ",\"n\":2"));
        assert_eq!(told(importer.tick_by(&mut kept, &judge)), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [1, 2].map(|n| line(&session, &format!(",\"n\":{n}")))
        );
    }

    /// The bound file gone, a copy of it takes the session over by the rule of the follower: on
    /// from the progress where it begins with the same line and is no shorter, so no line is read
    /// twice, and from its start where its first line differs, at the same length too.
    #[test]
    fn a_copy_takes_the_session_over_where_the_bound_file_is_gone() {
        let home = Home::new("import-importer-copy").unwrap();
        let (projects, session, mut kept, mut importer) = read_once(&home, "p-one");
        let copy = projects.join("p-two").join(SESSION);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&session, &copy).unwrap();
        // The old file is kept aside, so that no later file takes its identity.
        std::fs::rename(&session, home.folder().join("aside.jsonl")).unwrap();
        append(&copy, &line(&copy, ",\"n\":2"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(kept.0[1..], [line(&copy, ",\"n\":2")]);
        let again = projects.join("p-three").join(SESSION);
        std::fs::create_dir_all(again.parent().unwrap()).unwrap();
        let other: Vec<u8> = [8, 9]
            .map(|n| line(&again, &format!(",\"n\":{n}")))
            .concat();
        assert_eq!(other.len() as u64, std::fs::metadata(&copy).unwrap().len());
        std::fs::write(&again, &other).unwrap();
        std::fs::remove_file(&copy).unwrap();
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(kept.0[2..], [other]);
    }

    /// A new transcript that gets the inode of a file that a session left is another file: every
    /// line of it is read, though the file that was left is marked.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_transcript_with_the_inode_of_a_file_that_its_session_left_is_read_whole() {
        in_rounds("import-importer-given-again", |home| {
            let (projects, session, mut kept, mut importer) = read_once(home, "p-one");
            let aside = home.folder().join("aside.jsonl");
            std::fs::rename(&session, &aside).unwrap();
            let copy = projects.join("p-two").join(SESSION);
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::copy(&aside, &copy).unwrap();
            let left = importer.memory.bindings[KEY].identity;
            append(&copy, &line(&copy, ",\"n\":2"));
            assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
            assert!(importer.memory.marked.contains(&left), "the file left");
            let new = projects.join("p-one").join(OTHER);
            let lines = [1, 2].map(|n| line(&new, &format!(",\"n\":{n}"))).concat();
            if !given_again(&aside, &new, &lines) {
                return false;
            }
            assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
            assert_eq!(kept.0[2..], [lines]);
            true
        });
    }

    /// A memory that was kept before an identity held the time of its birth keeps its bindings and
    /// its marks: the file that its session left is read on from its end when it takes its session
    /// back, and the memory then holds each time of birth that the system tells.
    #[test]
    fn a_memory_without_the_times_of_birth_keeps_its_bindings_and_its_marks() {
        let mut world = World::new("import-importer-unborn", &["p-one"]);
        let session = world.session("p-one");
        let copy = world.session("p-two");
        let aside = world.home.folder().join("aside.jsonl");
        std::fs::rename(&session, &aside).unwrap();
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&aside, &copy).unwrap();
        append(&copy, &n(&copy, 2));
        assert_eq!(world.tick().0, 1);
        let written = world.importer.memory.clone();
        world.restart_without_births();
        // The bound file is found, and its binding is what it was.
        assert_eq!(world.tick(), (0, 0, Vec::new()));
        assert_eq!(world.importer.memory.bindings, written.bindings);
        // The file that the session left comes back, longer than what was read of the session.
        std::fs::remove_file(&copy).unwrap();
        append(&aside, &n(&session, 3));
        append(&aside, &n(&session, 4));
        std::fs::rename(&aside, &session).unwrap();
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        assert_eq!(world.lines(), [n(&session, 1), n(&copy, 2)].concat());
    }

    /// The bound file moved across volumes: another file, at the same path and with the same
    /// lines. The file at the path where the bound file was last found takes the session over
    /// before a copy that lies before it in the order of the walk, and it is read on from the
    /// progress.
    #[test]
    fn a_file_with_another_identity_at_the_bound_path_reads_on_from_the_progress() {
        let home = Home::new("import-importer-across").unwrap();
        let (projects, session, mut kept, mut importer) = read_once(&home, "p-one");
        let copy = projects.join("a-copy").join(SESSION);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&session, &copy).unwrap();
        assert_eq!(
            told(importer.tick(&mut kept)),
            (0, vec![twice(&copy, &session)])
        );
        let before = importer.memory.bindings[KEY].identity;
        // The old file is kept aside while the tick runs, so that its identity is not taken.
        let aside = home.folder().join("aside.jsonl");
        std::fs::rename(&session, &aside).unwrap();
        std::fs::copy(&aside, &session).unwrap();
        append(&session, &line(&session, ",\"n\":2"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_ne!(importer.memory.bindings[KEY].identity, before);
        std::fs::remove_file(&aside).unwrap();
        append(&session, &line(&session, ",\"n\":3"));
        assert_eq!(told(importer.tick(&mut kept)), (1, Vec::new()));
        assert_eq!(
            kept.0,
            [1, 2, 3].map(|n| line(&session, &format!(",\"n\":{n}")))
        );
    }

    /// The binding moves with a read alone: a copy chosen while the bound file is away, whose read
    /// a judgement refuses, does not take the session over, so the bound file that comes back is
    /// read on, and the copy is passed over.
    #[test]
    fn a_binding_moves_with_a_read_and_not_with_a_choice() {
        let home = Home::new("import-importer-moves").unwrap();
        let (projects, session, mut kept, mut importer) = read_once(&home, "p-one");
        let aside = home.folder().join("aside.jsonl");
        std::fs::rename(&session, &aside).unwrap();
        let copy = projects.join("p-two").join(SESSION);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&aside, &copy).unwrap();
        append(&copy, &line(&copy, ",\"n\":2"));
        // The read of its first line passes, and the read of the follower is refused.
        let judge = Refusing::new(vec![copy.clone()], 3);
        assert_eq!(
            told(importer.tick_by(&mut kept, &judge)),
            (0, vec![refused(&copy, &projects)])
        );
        std::fs::rename(&aside, &session).unwrap();
        append(&session, &line(&session, ",\"n\":2"));
        assert_eq!(
            told(importer.tick_by(&mut kept, &judge)),
            (1, vec![twice(&copy, &session)])
        );
        assert_eq!(
            kept.0,
            [1, 2].map(|n| line(&session, &format!(",\"n\":{n}")))
        );
    }

    /// The judgement of the system, which refuses each folder and each file at a path of the grants
    /// that a test makes: the seam through which a test plays a grant to another account on a
    /// folder or a file, and takes it back.
    #[derive(Default)]
    struct Grants {
        /// The judgement of the system.
        looks: folders::Looks,
        /// The paths that another account may write.
        granted: RefCell<BTreeSet<PathBuf>>,
        /// The paths that another account owns.
        theirs: RefCell<BTreeSet<PathBuf>>,
        /// The paths whose judgement does not read.
        unjudged: RefCell<BTreeSet<PathBuf>>,
    }

    impl Grants {
        fn grant(&self, path: &Path) {
            self.granted.borrow_mut().insert(path.to_owned());
        }

        fn take(&self, path: &Path) {
            self.granted.borrow_mut().remove(path);
        }
    }

    impl Judge for Grants {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if self.granted.borrow().contains(path) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "another account may write it, as a test",
                ));
            }
            if self.unjudged.borrow().contains(path) {
                return Err(io::Error::other("the judgement does not read, as a test"));
            }
            self.looks.judge(handle, path, what)
        }

        fn owned(&self, handle: &Handle, path: &Path) -> bool {
            !self.theirs.borrow().contains(path) && handle.owned().unwrap()
        }
    }

    /// A keeper that keeps the lines of each part that holds lines and every progress, which it
    /// gives back to a start, and refuses every part beyond `stops_after` parts of lines. While
    /// `dies`, a part of lines kills the daemon: the keeper panics, as a test.
    #[derive(Default)]
    struct Logged {
        lines: Vec<Vec<u8>>,
        bodies: Vec<Value>,
        stops_after: Option<usize>,
        dies: bool,
    }

    impl Keep for Logged {
        fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
            Ok(self.bodies.clone())
        }

        fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
            assert!(
                !(self.dies && !part.bytes.is_empty()),
                "the daemon is killed here, as a test"
            );
            if self
                .stops_after
                .is_some_and(|most| self.lines.len() >= most)
            {
                return Err(io::Error::other("the store stopped"));
            }
            let observed = Observed::default();
            self.bodies.extend(progress(&observed));
            if !part.bytes.is_empty() {
                self.lines.push(part.bytes.to_vec());
            }
            Ok(observed)
        }
    }

    /// A home with the folder to import `projects`, the grants of its tests, a keeper and an
    /// importer.
    struct World {
        home: Home,
        projects: PathBuf,
        grants: Grants,
        kept: Logged,
        importer: Importer,
    }

    impl World {
        /// A world with the transcripts of [`SESSION`] in each project folder of `projects`, each
        /// with its line 1, after a tick that read them.
        fn new(name: &str, projects: &[&str]) -> Self {
            let home = Home::new(name).unwrap();
            let folder = home.folder().join("projects");
            for project in projects {
                let session = folder.join(project).join(SESSION);
                std::fs::create_dir_all(session.parent().unwrap()).unwrap();
                std::fs::write(&session, n(&session, 1)).unwrap();
            }
            std::fs::create_dir_all(&folder).unwrap();
            assert!(folders::add(home.folder(), "claude-code", &folder).unwrap());
            let mut kept = Logged::default();
            let importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
            let mut world = Self {
                home,
                projects: folder,
                grants: Grants::default(),
                kept,
                importer,
            };
            if !projects.is_empty() {
                assert_eq!(world.tick().0, 1);
            }
            world
        }

        /// The transcript of [`SESSION`] in the project folder `project`.
        fn session(&self, project: &str) -> PathBuf {
            self.projects.join(project).join(SESSION)
        }

        /// A tick: the parts that it kept, the transcripts that it read on from their ends, and
        /// what it said.
        fn tick(&mut self) -> (u64, usize, Vec<String>) {
            let ticked = self.importer.tick_by(&mut self.kept, &self.grants);
            (ticked.parts, read_on(&ticked.said), ticked.said)
        }

        /// A tick in which the daemon is killed at its first part of lines, and a start from the
        /// home and the log with no stop: whether the tick reached that part.
        fn killed(&mut self) -> bool {
            self.kept.dies = true;
            let (importer, kept, grants) = (&mut self.importer, &mut self.kept, &self.grants);
            let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                importer.tick_by(kept, grants)
            }))
            .is_err();
            self.kept.dies = false;
            self.importer =
                Importer::start(self.home.folder(), "claude-code", no_resume, &mut self.kept)
                    .unwrap();
            died
        }

        /// A stop of the importer and a start from the home and the log.
        fn restart(&mut self) {
            self.importer.stop(&mut self.kept);
            self.importer =
                Importer::start(self.home.folder(), "claude-code", no_resume, &mut self.kept)
                    .unwrap();
        }

        /// A stop of the importer, and a start from the log and from the memory as it was kept
        /// before an identity held the time of its birth.
        fn restart_without_births(&mut self) {
            self.importer.stop(&mut self.kept);
            let mut memory = self.importer.memory.clone();
            for identity in self.importer.memory.identities() {
                memory.adopt(identity, identity.unborn());
            }
            memory.write(self.home.folder(), "claude-code").unwrap();
            self.importer =
                Importer::start(self.home.folder(), "claude-code", no_resume, &mut self.kept)
                    .unwrap();
        }

        /// The lines that the keeper took, in their order.
        fn lines(&self) -> Vec<u8> {
            self.kept.lines.concat()
        }
    }

    /// The line `k` of the transcript at `path`.
    fn n(path: &Path, k: u32) -> Vec<u8> {
        line(path, &format!(",\"n\":{k}"))
    }

    /// The lines `ks` of the transcript at `path`, in their order.
    fn lines_of(path: &Path, ks: &[u32]) -> Vec<u8> {
        ks.iter().flat_map(|&k| n(path, k)).collect()
    }

    /// The probe A of N3. A line that another account writes under a grant on the folder that holds
    /// a transcript is passed over when the folder passes again: the first read reads on from the
    /// end of the file, and a later line is read.
    #[test]
    fn a_line_written_under_a_grant_on_its_folder_is_passed_over() {
        let mut world = World::new("import-memory-folder", &["p-one"]);
        let session = world.session("p-one");
        let folder = world.projects.join("p-one");
        world.grants.grant(&folder);
        let (parts, _, said) = world.tick();
        assert_eq!((parts, said.len()), (0, 1), "{said:?}");
        append(&session, &n(&session, 2));
        world.grants.take(&folder);
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// The probe B of N3, and N10. A transcript whose read a grant refuses is marked by its
    /// identity: moved with its grant, as its folder renamed or the file moved into another folder,
    /// it stays marked, and once the grant is taken back it is read on from its end.
    #[test]
    fn a_refused_transcript_moved_with_its_grant_is_read_on_from_its_end() {
        for moved in ["folder", "file"] {
            let mut world = World::new(&format!("import-memory-moved-{moved}"), &["p-one"]);
            let session = world.session("p-one");
            world.grants.grant(&session);
            append(&session, &n(&session, 2));
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back, said.len()), (0, 0, 1), "{said:?}");
            let now = if moved == "folder" {
                let renamed = world.projects.join("p-renamed");
                std::fs::rename(world.projects.join("p-one"), &renamed).unwrap();
                renamed.join(SESSION)
            } else {
                let now = world.session("p-two");
                std::fs::create_dir_all(now.parent().unwrap()).unwrap();
                std::fs::rename(&session, &now).unwrap();
                now
            };
            world.grants.take(&session);
            world.grants.grant(&now);
            assert_eq!(world.tick().0, 0, "{moved}");
            world.grants.take(&now);
            let (parts, back, _) = world.tick();
            assert_eq!((parts, back), (0, 1), "{moved}");
            append(&now, &n(&now, 3));
            assert_eq!(world.tick().0, 1, "{moved}");
            assert_eq!(world.lines(), lines_of(&now, &[1, 3]), "{moved}");
        }
    }

    /// The restart probes of N4. A folder that the first tick after a start sees refused marks the
    /// session whose file lay under it when it was last found, by the memory of the home: renamed
    /// with its grant, or the file moved out of it by the user, the transcript is read on from its
    /// end, and a later line is read.
    #[test]
    fn a_refusal_at_the_first_tick_after_a_start_marks_what_was_read_before() {
        for moved in ["folder", "file"] {
            let mut world = World::new(&format!("import-memory-start-{moved}"), &["p-one"]);
            let session = world.session("p-one");
            let folder = world.projects.join("p-one");
            world.importer.stop(&mut world.kept);
            world.grants.grant(&folder);
            append(&session, &n(&session, 2));
            world.restart();
            assert_eq!(world.tick().0, 0);
            let now = if moved == "folder" {
                let renamed = world.projects.join("p-renamed");
                std::fs::rename(&folder, &renamed).unwrap();
                world.grants.take(&folder);
                world.grants.grant(&renamed);
                assert_eq!(world.tick().0, 0, "{moved}");
                world.grants.take(&renamed);
                renamed.join(SESSION)
            } else {
                let now = world.session("p-two");
                std::fs::create_dir_all(now.parent().unwrap()).unwrap();
                std::fs::rename(&session, &now).unwrap();
                now
            };
            let (parts, back, _) = world.tick();
            assert_eq!((parts, back), (0, 1), "{moved}");
            append(&now, &n(&now, 3));
            assert_eq!(world.tick().0, 1, "{moved}");
            assert_eq!(world.lines(), lines_of(&now, &[1, 3]), "{moved}");
        }
    }

    /// A stop between a refusal and the pass keeps the mark: the memory is in the home, and the
    /// first read after the start reads on from the end.
    #[test]
    fn a_stop_between_a_refusal_and_the_pass_keeps_the_mark() {
        let mut world = World::new("import-memory-stop", &["p-one"]);
        let session = world.session("p-one");
        let folder = world.projects.join("p-one");
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        append(&session, &n(&session, 2));
        world.grants.take(&folder);
        world.restart();
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// N5. A name that another account hides under a refused folder changes nothing: the folder
    /// hands its mark at its pass to each file of the user under it, whatever its name, so a file
    /// given back the name of a transcript is read on from its end, one that was never read as
    /// well. A listing denied at the pass changes nothing either: the folder is refused as it was,
    /// with nothing said again, and keeps its mark until a pass that lists it.
    #[test]
    fn a_hidden_name_or_a_denied_listing_changes_nothing() {
        let mut world = World::new("import-memory-hidden", &["p-one"]);
        let session = world.session("p-one");
        let folder = world.projects.join("p-one");
        let other = folder.join(OTHER);
        std::fs::write(&other, n(&other, 1)).unwrap();
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        let hidden = [folder.join("one.hidden"), folder.join("two.hidden")];
        for (path, at) in [&session, &other].into_iter().zip(&hidden) {
            append(path, &n(path, 2));
            std::fs::rename(path, at).unwrap();
        }
        world.grants.take(&folder);
        deny_listing(&folder, true);
        let (parts, back, said) = world.tick();
        deny_listing(&folder, false);
        assert_eq!((parts, back, said.len()), (0, 0, 0), "{said:?}");
        assert_eq!(world.tick().0, 0);
        for (path, at) in [&session, &other].into_iter().zip(&hidden) {
            std::fs::rename(at, path).unwrap();
        }
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 2));
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// A marked folder of a memory that was kept before an identity held the time of its birth hands
    /// its mark at its first pass to each file under it, whatever its name: a transcript hidden
    /// there and never read is read on from its end once it has its name again.
    #[test]
    fn a_marked_folder_of_a_memory_without_births_hands_its_mark_to_a_hidden_name() {
        let mut world = World::new("import-memory-unborn-hidden", &["p-one"]);
        let session = world.session("p-one");
        let folder = world.projects.join("p-one");
        let other = folder.join(OTHER);
        std::fs::write(&other, n(&other, 1)).unwrap();
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        let hidden = folder.join("two.hidden");
        std::fs::rename(&other, &hidden).unwrap();
        world.restart_without_births();
        world.grants.take(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::rename(&hidden, &other).unwrap();
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        assert_eq!(world.lines(), n(&session, 1));
    }

    /// N11 and N12. A refused folder renamed with its grant, which no tick sees at its new path
    /// refused, keeps its mark by its identity: the transcript under it is read on from its end.
    /// A folder made again at the old path is another folder, and its transcript is read whole.
    #[test]
    fn a_refused_folder_renamed_keeps_its_mark_and_one_made_at_its_path_is_another() {
        let mut world = World::new("import-memory-renamed", &["p-one"]);
        let folder = world.projects.join("p-one");
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        let renamed = world.projects.join("p-renamed");
        std::fs::rename(&folder, &renamed).unwrap();
        let session = renamed.join(SESSION);
        append(&session, &n(&session, 2));
        world.grants.take(&folder);
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        let again = folder.join(OTHER);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&again, lines_of(&again, &[1, 2])).unwrap();
        assert_eq!(world.tick(), (1, 0, Vec::new()));
        assert_eq!(
            world.lines(),
            [n(&session, 1), lines_of(&again, &[1, 2])].concat()
        );
    }

    /// The case 375 and N14. A transcript that the user moved out of a folder before a tick saw the
    /// folder refused is not marked by it: the walk finds it where it lies first, and a line
    /// written then is read. A copy that the user makes out of a folder that a tick saw refused is
    /// another file: it takes its session over, read on from its end.
    #[test]
    fn a_move_out_before_the_refusal_is_read_and_a_copy_after_it_is_read_on_from_its_end() {
        let mut world = World::new("import-memory-375", &["p-one"]);
        let session = world.session("p-one");
        let moved = world.session("p-two");
        std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
        std::fs::rename(&session, &moved).unwrap();
        world.grants.grant(&world.projects.join("p-one"));
        append(&moved, &n(&moved, 2));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&moved, &[1, 2]));
        let mut world = World::new("import-memory-n14", &["p-one"]);
        let session = world.session("p-one");
        world.grants.grant(&world.projects.join("p-one"));
        append(&session, &n(&session, 2));
        assert_eq!(world.tick().0, 0);
        let copy = world.session("p-two");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&session, &copy).unwrap();
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&copy, &n(&copy, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&copy, &[1, 3]));
    }

    /// A folder to import that is away for a tick, or for two, changes nothing: what the user wrote
    /// meanwhile is read when it is back.
    #[test]
    fn a_listed_folder_away_for_a_tick_or_two_changes_nothing() {
        for away in 1..=2 {
            let mut world = World::new(&format!("import-memory-away-{away}"), &["p-one"]);
            let session = world.session("p-one");
            let aside = world.home.folder().join("aside");
            std::fs::rename(&world.projects, &aside).unwrap();
            for _ in 0..away {
                assert_eq!(world.tick().0, 0);
            }
            let there = aside.join("p-one").join(SESSION);
            append(&there, &n(&there, 2));
            std::fs::rename(&aside, &world.projects).unwrap();
            assert_eq!(world.tick().0, 1);
            assert_eq!(world.lines(), lines_of(&session, &[1, 2]), "{away}");
        }
    }

    /// A tick that the store stops short under a folder that passes again loses no mark: each file
    /// keeps the mark that the folder handed it until its first read.
    #[test]
    fn a_tick_stopped_short_under_a_folder_that_passes_loses_no_mark() {
        let mut world = World::new("import-memory-short", &[]);
        let folder = world.projects.join("p-one");
        let files = [folder.join(SESSION), folder.join(OTHER)];
        std::fs::create_dir_all(&folder).unwrap();
        for path in &files {
            std::fs::write(path, n(path, 1)).unwrap();
        }
        assert_eq!(world.tick().0, 2);
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        for path in &files {
            append(path, &n(path, 2));
        }
        world.grants.take(&folder);
        world.kept.stops_after = Some(world.kept.lines.len());
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 0), "{said:?}");
        world.kept.stops_after = None;
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 2));
        for path in &files {
            append(path, &n(path, 3));
        }
        assert_eq!(world.tick().0, 2);
        assert_eq!(
            world.lines(),
            [
                n(&files[0], 1),
                n(&files[1], 1),
                n(&files[0], 3),
                n(&files[1], 3)
            ]
            .concat()
        );
    }

    /// S12. A first tick after a start that the store stops short marks nothing: the later ticks
    /// read every line of the user.
    #[test]
    fn a_short_first_tick_reads_every_line_later() {
        let mut world = World::new("import-memory-s12", &[]);
        let paths = [
            world.session("p-one"),
            world.projects.join("p-two").join(OTHER),
            world
                .projects
                .join("p-three")
                .join("30000000-0000-4000-8000-000000000003.jsonl"),
        ];
        for path in &paths {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, lines_of(path, &[1, 2, 3, 4, 5])).unwrap();
        }
        world.restart();
        world.kept.stops_after = Some(1);
        assert_eq!(world.tick().0, 1);
        world.kept.stops_after = None;
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (2, 0), "{said:?}");
        let lines = world.lines();
        assert_eq!(lines.iter().filter(|&&byte| byte == b'\n').count(), 15);
    }

    /// G12. A folder to import that is away at the first tick after a start, while a folder of
    /// another listed folder is refused, marks nothing: its transcript is read whole when it is
    /// back, what the user wrote meanwhile as well.
    #[test]
    fn a_folder_away_at_the_first_tick_after_a_start_reads_every_line() {
        let mut world = World::new("import-memory-g12", &["p-one"]);
        let session = world.session("p-one");
        let more = world.home.folder().join("more");
        let refused = more.join("p-two");
        std::fs::create_dir_all(&refused).unwrap();
        assert!(folders::add(world.home.folder(), "claude-code", &more).unwrap());
        world.grants.grant(&refused);
        world.importer.stop(&mut world.kept);
        let aside = world.home.folder().join("aside");
        std::fs::rename(&world.projects, &aside).unwrap();
        world.restart();
        assert_eq!(world.tick().0, 0);
        let there = aside.join("p-one").join(SESSION);
        append(&there, &lines_of(&there, &[2, 3, 4, 5]));
        std::fs::rename(&aside, &world.projects).unwrap();
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 2, 3, 4, 5]));
    }

    /// D78 and D89, the cost cases. A refused folder that the user deletes, having copied its
    /// transcript out, while another folder stays refused or a folder to import is away: the copy
    /// takes the session over, read on from its end, and every line that the user writes into it
    /// then is read.
    #[test]
    fn a_copy_out_of_a_deleted_folder_is_read_while_another_stays_refused_or_away() {
        for other in ["refused", "away"] {
            let mut world = World::new(&format!("import-memory-d78-{other}"), &["p-one"]);
            let session = world.session("p-one");
            let folder = world.projects.join("p-one");
            let more = world.home.folder().join("more");
            std::fs::create_dir_all(more.join("p-two")).unwrap();
            assert!(folders::add(world.home.folder(), "claude-code", &more).unwrap());
            world.grants.grant(&folder);
            if other == "refused" {
                world.grants.grant(&more.join("p-two"));
            } else {
                std::fs::rename(&more, world.home.folder().join("more-away")).unwrap();
            }
            assert_eq!(world.tick().0, 0);
            let copy = world.session("p-three");
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::copy(&session, &copy).unwrap();
            std::fs::remove_dir_all(&folder).unwrap();
            let (parts, back, _) = world.tick();
            assert_eq!((parts, back), (0, 0), "{other}: nothing to pass over");
            append(&copy, &n(&copy, 2));
            assert_eq!(world.tick().0, 1, "{other}");
            append(&copy, &n(&copy, 3));
            assert_eq!(world.tick().0, 1, "{other}");
            assert_eq!(world.lines(), lines_of(&copy, &[1, 2, 3]), "{other}");
        }
    }

    /// D90, the cost case. A session whose folder to import is away, and whose copy the user keeps
    /// in another folder to import, is read in the copy: every line written while the folder is
    /// away is read.
    #[test]
    fn a_copy_of_a_session_whose_folder_is_away_is_read() {
        let mut world = World::new("import-memory-d90", &["p-one"]);
        let session = world.session("p-one");
        let more = world.home.folder().join("more");
        let copy = more.join("p-one").join(SESSION);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        assert!(folders::add(world.home.folder(), "claude-code", &more).unwrap());
        std::fs::copy(&session, &copy).unwrap();
        assert_eq!(world.tick().0, 0);
        std::fs::rename(&world.projects, world.home.folder().join("aside")).unwrap();
        append(&copy, &n(&copy, 2));
        assert_eq!(world.tick().0, 1);
        append(&copy, &n(&copy, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&copy, &[1, 2, 3]));
    }

    /// A marked folder keeps its mark while a folder under it is refused: a transcript that the
    /// user moves into it from the refused folder under it is read on from its end at its first
    /// read there, so the line that another account wrote into it is passed over.
    #[test]
    fn a_folder_keeps_its_mark_while_a_folder_under_it_is_refused() {
        let mut world = World::new("import-memory-under", &[]);
        let folder = world.projects.join("p-one");
        let under = folder.join("sub");
        let there = under.join(OTHER);
        std::fs::create_dir_all(&under).unwrap();
        world.grants.grant(&folder);
        world.grants.grant(&under);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&there, lines_of(&there, &[1, 2])).unwrap();
        world.grants.take(&folder);
        assert_eq!(world.tick().0, 0);
        let moved = folder.join(OTHER);
        std::fs::rename(&there, &moved).unwrap();
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&moved, &n(&moved, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&moved, 3));
    }

    /// The file that a session leaves for another is marked: where it takes its session back, it is
    /// read on from its end, so the lines written into it while the session was bound elsewhere are
    /// not read, the cost of the mark.
    #[test]
    fn the_file_that_a_session_leaves_is_read_on_from_its_end_when_it_takes_it_back() {
        let mut world = World::new("import-memory-left", &["p-one"]);
        let session = world.session("p-one");
        let aside = world.home.folder().join("aside.jsonl");
        std::fs::rename(&session, &aside).unwrap();
        let copy = world.session("p-two");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&aside, &copy).unwrap();
        append(&copy, &n(&copy, 2));
        assert_eq!(world.tick().0, 1);
        append(&aside, &lines_of(&session, &[3, 5]));
        std::fs::remove_file(&copy).unwrap();
        std::fs::rename(&aside, &session).unwrap();
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&session, &n(&session, 4));
        assert_eq!(world.tick().0, 1);
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&copy, 2), n(&session, 4)].concat()
        );
    }

    /// What another account owns is never marked, so it cannot grow the memory: a folder of its own
    /// that a tick refuses leaves the marks as they stood, and one of the user's is marked.
    #[test]
    fn what_another_account_owns_is_never_marked() {
        let mut world = World::new("import-memory-owner", &[]);
        let theirs = world.projects.join("theirs");
        let mine = world.projects.join("mine");
        for folder in [&theirs, &mine] {
            std::fs::create_dir_all(folder).unwrap();
            world.grants.grant(folder);
        }
        world.grants.theirs.borrow_mut().insert(theirs.clone());
        assert_eq!(world.tick().0, 0);
        let mine = Handle::listed(&mine).unwrap().identity().unwrap();
        assert_eq!(world.importer.memory.marked, BTreeSet::from([mine]));
        let kept = Memory::read(world.home.folder(), "claude-code").unwrap();
        assert_eq!(
            kept.marked,
            BTreeSet::from([mine]),
            "the memory in the home"
        );
    }

    /// A folder under a listed folder whose listing the system denies the user, by a mode or a deny
    /// entry, is refused and said once, and marked, as the user owns it: the session whose
    /// transcript lay under it is marked, and the folder hands its mark at its pass to a transcript
    /// that came under it meanwhile, so that what was written into each while the folder was
    /// denied is passed over when the listing is allowed again, and a later line is read. Where the
    /// system lets the user list past the denial, as the process of a runner may, the test says so
    /// and holds the read alone.
    #[test]
    fn a_folder_whose_listing_is_denied_is_refused_and_marks_its_session() {
        let mut world = World::new("import-memory-denied", &[]);
        let under = world.projects.join("p-one").join("sub");
        let (session, other) = (under.join(SESSION), under.join(OTHER));
        std::fs::create_dir_all(&under).unwrap();
        std::fs::write(&session, n(&session, 1)).unwrap();
        assert_eq!(world.tick().0, 1);
        deny_listing(&under, true);
        append(&session, &n(&session, 2));
        std::fs::write(&other, lines_of(&other, &[1, 2])).unwrap();
        let (parts, back, said) = world.tick();
        deny_listing(&under, false);
        if parts > 0 {
            eprintln!("the system lets this process list past the denial");
            return;
        }
        assert_eq!(back, 0);
        assert!(
            said.iter()
                .any(|line| line.contains("is passed over, with everything under it")),
            "{said:?}"
        );
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 2));
        append(&session, &n(&session, 3));
        append(&other, &n(&other, 3));
        assert_eq!(world.tick().0, 2);
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&session, 3), n(&other, 3)].concat()
        );
    }

    /// A listed folder whose listing the system denies the user is refused whole and marked, as the
    /// user owns it, and marks the session whose transcript lay under it; at its pass it hands its
    /// mark to a transcript that came under it meanwhile. What was written while it was denied is
    /// passed over when the listing is allowed again, and a later line is read. Where the system
    /// lets the user list past the denial, the test says so and holds nothing more.
    #[test]
    fn a_listed_folder_whose_listing_is_denied_is_refused_whole_and_marks_its_session() {
        let mut world = World::new("import-memory-denied-listed", &["p-one"]);
        let session = world.session("p-one");
        let other = world.projects.join("p-one").join(OTHER);
        append(&session, &n(&session, 2));
        std::fs::write(&other, lines_of(&other, &[1, 2])).unwrap();
        deny_listing(&world.projects, true);
        let (parts, back, said) = world.tick();
        deny_listing(&world.projects, false);
        if parts > 0 {
            eprintln!("the system lets this process list past the denial");
            return;
        }
        assert_eq!(back, 0);
        assert!(
            said.iter()
                .any(|line| line.contains("to import is refused")),
            "{said:?}"
        );
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 2));
        append(&session, &n(&session, 3));
        append(&other, &n(&other, 3));
        assert_eq!(world.tick().0, 2);
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&session, 3), n(&other, 3)].concat()
        );
    }

    /// A marked folder keeps its mark while a folder under it whose listing the system denies the
    /// user lies under it, as while one that a judgement refuses does: a transcript that the user
    /// moves into it from the denied folder is read on from its end at its first read there. Where
    /// the system lets the user list past the denial, the test says so and holds nothing more.
    #[test]
    fn a_folder_keeps_its_mark_while_a_folder_under_it_is_denied() {
        let mut world = World::new("import-memory-denied-under", &[]);
        let folder = world.projects.join("p-one");
        let under = folder.join("sub");
        let there = under.join(OTHER);
        std::fs::create_dir_all(&under).unwrap();
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&there, lines_of(&there, &[1, 2])).unwrap();
        world.grants.take(&folder);
        deny_listing(&under, true);
        let (parts, _, _) = world.tick();
        deny_listing(&under, false);
        if parts > 0 {
            eprintln!("the system lets this process list past the denial");
            return;
        }
        let moved = folder.join(OTHER);
        std::fs::rename(&there, &moved).unwrap();
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&moved, &n(&moved, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&moved, 3));
    }

    /// A folder that no look reaches, as one under a folder that the user may list and not search,
    /// is refused with no identity: the session whose transcript lay under its path is marked, so
    /// that what was written meanwhile is passed over, and a later line is read.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_no_look_reaches_marks_the_session_under_its_path() {
        use std::os::unix::fs::PermissionsExt as _;

        let mut world = World::new("import-memory-unsearched", &[]);
        let folder = world.projects.join("p-one");
        let session = folder.join("sub").join(SESSION);
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        std::fs::write(&session, n(&session, 1)).unwrap();
        assert_eq!(world.tick().0, 1);
        append(&session, &n(&session, 2));
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o600)).unwrap();
        let (parts, back, said) = world.tick();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        if parts == 1 {
            eprintln!("the system lets this process search past the mode");
            return;
        }
        assert_eq!((parts, back), (0, 0), "{said:?}");
        let (parts, back, _) = world.tick();
        assert_eq!((parts, back), (0, 1));
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// Holds the file or the folder at `path` so that the importer's open of it fails with an
    /// error that is neither "not found" nor "denied by its rights": on Windows an open that shares
    /// nothing, as any account that may read the file or list the folder can make; on the systems
    /// with file modes a mode that lets its owner nothing, of a file. It is let go when it drops.
    struct Shut {
        #[cfg(windows)]
        _file: std::fs::File,
        #[cfg(unix)]
        path: PathBuf,
    }

    fn shut(path: &Path) -> Shut {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_READ_DATA, SYNCHRONIZE,
            };
            let file = std::fs::OpenOptions::new()
                .access_mode(FILE_READ_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
                .share_mode(0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(path)
                .unwrap();
            Shut { _file: file }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
            Shut {
                path: path.to_owned(),
            }
        }
    }

    #[cfg(unix)]
    impl Drop for Shut {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = if self.path.is_dir() { 0o700 } else { 0o600 };
            std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    }

    /// D104, P1 of the review of #415. A transcript that does not open at the pass of a marked
    /// folder, as one that an account that may read it holds open sharing nothing on Windows, or
    /// one whose mode lets its owner nothing elsewhere, is refused and marked: what was written
    /// while the folder was refused is passed over once it opens, and a later line is read.
    #[test]
    fn a_transcript_that_does_not_open_at_the_pass_of_a_marked_folder_is_refused_and_marked() {
        let mut world = World::new("import-unopened-file", &[]);
        let folder = world.projects.join("p-one");
        std::fs::create_dir_all(&folder).unwrap();
        let session = folder.join(SESSION);
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&session, n(&session, 1)).unwrap();
        world.grants.take(&folder);
        let held = shut(&session);
        let (parts, back, said) = world.tick();
        drop(held);
        assert_eq!((parts, back), (0, 0), "{said:?}");
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 2));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&session, 2));
    }

    /// D104 (a). A file of another name under a marked folder that does not open at its pass keeps
    /// the mark of the folder: once the file opens, the folder hands it its mark, so a transcript
    /// that no tick read, whose name is given back to it, is read on from its end.
    #[test]
    fn a_marked_folder_keeps_its_mark_while_a_file_under_it_does_not_open() {
        let mut world = World::new("import-unopened-other", &[]);
        let folder = world.projects.join("p-one");
        std::fs::create_dir_all(&folder).unwrap();
        let session = folder.join(SESSION);
        let hidden = folder.join("one.hidden");
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&session, n(&session, 1)).unwrap();
        std::fs::rename(&session, &hidden).unwrap();
        world.grants.take(&folder);
        let held = shut(&hidden);
        let (parts, back, said) = world.tick();
        drop(held);
        assert_eq!((parts, back), (0, 0), "{said:?}");
        assert_eq!(world.tick().0, 0);
        std::fs::rename(&hidden, &session).unwrap();
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 2));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&session, 2));
    }

    /// D104 (a), the probe of the re-check of #415. A transcript under a marked folder whose owner
    /// took away its search right neither opens nor is looked at, so it is refused with no
    /// identity, and the folder keeps its mark: once the folder may be searched again, the
    /// transcript takes the mark, so the line written while the folder was refused is passed over,
    /// and a later line is read.
    #[cfg(unix)]
    #[test]
    fn a_marked_folder_keeps_its_mark_while_a_transcript_under_it_is_not_looked_at() {
        use std::os::unix::fs::PermissionsExt as _;

        let mut world = World::new("import-unlooked-transcript", &[]);
        let folder = world.projects.join("p-one");
        std::fs::create_dir_all(&folder).unwrap();
        let session = folder.join(SESSION);
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&session, n(&session, 1)).unwrap();
        world.grants.take(&folder);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o400)).unwrap();
        if std::fs::symlink_metadata(&session).is_ok() {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
            eprintln!("the system lets this process search past the mode");
            return;
        }
        let (parts, back, said) = world.tick();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!((parts, back), (0, 0), "{said:?}");
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 2));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&session, 2));
    }

    /// The judgement of the grants of a test, which holds the file `hold` as [`shut`] does at the
    /// judgement of the folder `at` by the walk: after the walk opened what lies before that folder
    /// and before any read.
    struct HoldingAt<'a> {
        grants: &'a Grants,
        at: PathBuf,
        hold: PathBuf,
        held: RefCell<Option<Shut>>,
    }

    impl Judge for HoldingAt<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.grants.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if what == What::Folder && path == self.at && self.held.borrow().is_none() {
                *self.held.borrow_mut() = Some(shut(&self.hold));
            }
            self.grants.judge(handle, path, what)
        }

        fn owned(&self, handle: &Handle, path: &Path) -> bool {
            self.grants.owned(handle, path)
        }
    }

    /// D104. A transcript that the walk opened and that does not open at its read is refused and
    /// marked, with its session: a line written under a grant that no judgement saw, as the open
    /// failed, is passed over once it opens, and a later line is read.
    #[test]
    fn a_transcript_that_does_not_open_at_its_read_is_refused_and_marked() {
        let mut world = World::new("import-unopened-read", &["p-one"]);
        let session = world.session("p-one");
        std::fs::create_dir_all(world.projects.join("p-two")).unwrap();
        world.grants.grant(&session);
        append(&session, &n(&session, 2));
        let holding = HoldingAt {
            grants: &world.grants,
            at: world.projects.join("p-two"),
            hold: session.clone(),
            held: RefCell::new(None),
        };
        let ticked = world.importer.tick_by(&mut world.kept, &holding);
        assert!(holding.held.borrow().is_some());
        drop(holding);
        assert_eq!(
            (ticked.parts, read_on(&ticked.said)),
            (0, 0),
            "{:?}",
            ticked.said
        );
        assert!(
            ticked
                .said
                .iter()
                .any(|line| line.contains("does not open")),
            "{:?}",
            ticked.said
        );
        world.grants.take(&session);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// D104, P2 of the review of #415. A folder under a marked folder that another account that
    /// may list it holds open sharing nothing at its pass is refused, looked at for its identity
    /// and its owner alone, and marked, and the marked folder keeps its mark: what was written
    /// meanwhile is passed over once it opens, and a later line is read.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_does_not_open_at_the_pass_of_a_marked_folder_is_refused_and_marked() {
        let mut world = World::new("import-unopened-folder", &[]);
        let folder = world.projects.join("p-one");
        let sub = folder.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let session = sub.join(SESSION);
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&session, n(&session, 1)).unwrap();
        world.grants.take(&folder);
        let held = shut(&sub);
        let (parts, back, said) = world.tick();
        drop(held);
        assert_eq!((parts, back), (0, 0), "{said:?}");
        assert!(
            said.iter()
                .any(|line| line.contains(&*sub.to_string_lossy())),
            "{said:?}"
        );
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 2));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&session, 2));
    }

    /// D104, P3 of the review of #415. The folder of a bound session that another account holds
    /// open sharing nothing while a grant on it stands, which no judgement sees, is refused, and
    /// marks the folder and the session: the line written meanwhile is passed over, and a later
    /// line is read.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_does_not_open_while_a_grant_on_it_stands_marks_its_session() {
        let mut world = World::new("import-unopened-grant", &["p-one"]);
        let folder = world.projects.join("p-one");
        let session = world.session("p-one");
        let held = shut(&folder);
        world.grants.grant(&folder);
        append(&session, &n(&session, 2));
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back, said.len()), (0, 0, 1), "{said:?}");
        world.grants.take(&folder);
        drop(held);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// D104, P4 of the review of #415. A transcript under an oplock at the pass of a marked folder,
    /// whose open the walk leaves at once, is refused and marked as one that does not open: what
    /// was written while the folder was refused is passed over once it opens.
    #[cfg(windows)]
    #[test]
    fn a_transcript_under_an_oplock_at_the_pass_of_a_marked_folder_is_refused_and_marked() {
        use crate::daemon::home::testing::oplock;

        let mut world = World::new("import-unopened-oplock", &[]);
        let folder = world.projects.join("p-one");
        std::fs::create_dir_all(&folder).unwrap();
        let session = folder.join(SESSION);
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        std::fs::write(&session, n(&session, 1)).unwrap();
        world.grants.take(&folder);
        let held = oplock::hold(&session);
        let (parts, back, said) = world.tick();
        drop(held);
        assert_eq!((parts, back), (0, 0), "{said:?}");
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 2));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), n(&session, 2));
    }

    /// D104. A bound transcript that does not open while a grant on it stands, which no judgement
    /// sees, is refused and marked with its session: the line written meanwhile is passed over,
    /// and a later line is read.
    #[test]
    fn a_bound_transcript_that_does_not_open_while_a_grant_on_it_stands_is_marked() {
        let mut world = World::new("import-unopened-bound", &["p-one"]);
        let session = world.session("p-one");
        world.grants.grant(&session);
        append(&session, &n(&session, 2));
        let held = shut(&session);
        let (parts, back, said) = world.tick();
        drop(held);
        assert_eq!((parts, back, said.len()), (0, 0, 1), "{said:?}");
        world.grants.take(&session);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// D104. A listed folder that another account that may list it holds open sharing nothing
    /// while a grant on it stands is refused whole, looked at for its identity and its owner, and
    /// marked: the line written meanwhile under it is passed over, and a later line is read.
    #[cfg(windows)]
    #[test]
    fn a_listed_folder_that_does_not_open_is_refused_whole_and_marked() {
        let mut world = World::new("import-unopened-listed", &["p-one"]);
        let session = world.session("p-one");
        let held = shut(&world.projects);
        world.grants.grant(&world.projects);
        append(&session, &n(&session, 2));
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back, said.len()), (0, 0, 1), "{said:?}");
        assert!(said[0].contains("is refused"), "{said:?}");
        let listed = world.projects.clone();
        world.grants.take(&listed);
        drop(held);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// D104. A judgement that does not read, of a folder at the walk or of a transcript at its
    /// read, refuses it as a judgement that refuses does: the line written meanwhile is passed
    /// over, and a later line is read.
    #[test]
    fn a_judgement_that_does_not_read_refuses() {
        for unjudged in ["folder", "transcript"] {
            let mut world = World::new(&format!("import-unjudged-{unjudged}"), &["p-one"]);
            let session = world.session("p-one");
            let at = if unjudged == "folder" {
                world.projects.join("p-one")
            } else {
                session.clone()
            };
            world.grants.unjudged.borrow_mut().insert(at.clone());
            append(&session, &n(&session, 2));
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back, said.len()), (0, 0, 1), "{unjudged}: {said:?}");
            world.grants.unjudged.borrow_mut().remove(&at);
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back), (0, 1), "{unjudged}: {said:?}");
            append(&session, &n(&session, 3));
            assert_eq!(world.tick().0, 1, "{unjudged}");
            assert_eq!(world.lines(), lines_of(&session, &[1, 3]), "{unjudged}");
        }
    }

    /// The transcript of [`OTHER`] in the project folder `p-two` of `world`, with its line 1, after
    /// a tick that read it.
    fn other_read(world: &mut World) -> PathBuf {
        let other = world.projects.join("p-two").join(OTHER);
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, n(&other, 1)).unwrap();
        assert_eq!(world.tick().0, 1);
        other
    }

    /// D105, P6 of the review of #415. A daemon killed in a tick after a judgement at a read refused
    /// a transcript, of the bound file of a session or of a file that takes a session over, forgets
    /// no mark: the memory is written at once after the refusal, so the first read after the start
    /// reads on from the end, and a later line is read.
    #[test]
    fn a_kill_after_a_refusal_at_a_read_forgets_no_mark() {
        for refused in ["bound", "chosen"] {
            let mut world = World::new(&format!("import-killed-{refused}"), &["p-one"]);
            let session = world.session("p-one");
            let other = other_read(&mut world);
            let file = if refused == "bound" {
                session.clone()
            } else {
                let copy = world.session("p-three");
                std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
                std::fs::copy(&session, &copy).unwrap();
                std::fs::remove_file(&session).unwrap();
                copy
            };
            world.grants.grant(&file);
            append(&file, &n(&file, 2));
            append(&other, &n(&other, 2));
            assert!(world.killed(), "{refused}");
            world.grants.take(&file);
            let (_, back, said) = world.tick();
            assert_eq!(back, 1, "{refused}: {said:?}");
            append(&file, &n(&file, 3));
            world.tick();
            assert_eq!(
                world.lines(),
                [n(&session, 1), n(&other, 1), n(&other, 2), n(&file, 3)].concat(),
                "{refused}"
            );
        }
    }

    /// Half A L3 of the review of #415. A daemon killed in a tick after its walk refused a folder
    /// forgets no mark: the memory is written before any transcript is read, so the first read
    /// after the start reads on from the end, and a later line is read.
    #[test]
    fn a_kill_after_the_walk_refused_a_folder_forgets_no_mark() {
        let mut world = World::new("import-killed-walk", &["p-one"]);
        let session = world.session("p-one");
        let folder = world.projects.join("p-one");
        let other = other_read(&mut world);
        world.grants.grant(&folder);
        append(&session, &n(&session, 2));
        append(&other, &n(&other, 2));
        assert!(world.killed());
        world.grants.take(&folder);
        let (_, back, said) = world.tick();
        assert_eq!(back, 1, "{said:?}");
        append(&session, &n(&session, 3));
        world.tick();
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&other, 1), n(&other, 2), n(&session, 3)].concat()
        );
    }

    /// D105. A daemon killed in a tick after a file took a session over, with no grant, forgets no
    /// mark of the file that the session left: the memory is written at once after the take-over,
    /// so where the left file comes back and takes its session back, the line written in it while
    /// the session was bound to the other file is passed over, and a later line is read.
    #[test]
    fn a_kill_after_a_take_over_forgets_no_mark_of_the_left_file() {
        let mut world = World::new("import-killed-take-over", &["p-one"]);
        let session = world.session("p-one");
        let other = other_read(&mut world);
        let aside = world.home.folder().join(SESSION);
        let copy = world.session("p-three");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&session, &copy).unwrap();
        std::fs::rename(&session, &aside).unwrap();
        append(&other, &n(&other, 2));
        assert!(world.killed());
        append(&aside, &n(&session, 2));
        std::fs::rename(&aside, &session).unwrap();
        std::fs::remove_file(&copy).unwrap();
        let (_, back, said) = world.tick();
        assert_eq!(back, 1, "{said:?}");
        append(&session, &n(&session, 3));
        world.tick();
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&other, 1), n(&other, 2), n(&session, 3)].concat()
        );
    }

    /// Makes the memory of the importer of `world` unwritable, and gives the path whose removal
    /// makes it writable again: a folder at the place where the memory is written before it is
    /// moved onto its file fails every write of it, on every system and for every account.
    fn unwritable(world: &World) -> PathBuf {
        let mut beside =
            super::super::memory::file(world.home.folder(), "claude-code").into_os_string();
        beside.push(".new");
        let beside = PathBuf::from(beside);
        std::fs::create_dir(&beside).unwrap();
        beside
    }

    /// D105. Where the memory cannot be written, the importer says so once and the tick reads
    /// nothing more, and the next tick tries again: once it is written, the reads go on. The grant
    /// is taken back before the second tick, so that no refusal at a read stops that tick: the
    /// failed save after its walk alone keeps back the read on from the end of the refused
    /// transcript and the new line of the other.
    #[test]
    fn a_memory_that_cannot_be_written_stops_the_reads() {
        let mut world = World::new("import-memory-unwritable", &["p-one"]);
        let session = world.session("p-one");
        let other = other_read(&mut world);
        let beside = unwritable(&world);
        world.grants.grant(&session);
        append(&session, &n(&session, 2));
        append(&other, &n(&other, 2));
        let (parts, _, said) = world.tick();
        assert_eq!(parts, 0, "{said:?}");
        assert!(
            said.iter()
                .any(|line| line.contains("memory of the import cannot be written")),
            "{said:?}"
        );
        world.grants.take(&session);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back, said.len()), (0, 0, 0), "{said:?}");
        std::fs::remove_dir(&beside).unwrap();
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (1, 1), "{said:?}");
        append(&session, &n(&session, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&other, 1), n(&other, 2), n(&session, 3)].concat()
        );
    }

    /// D105. Where the memory cannot be written once a judgement refused a file of a session at its
    /// choice, the tick reads nothing more: the new line of the other is not handed on. The
    /// refusal is kept once the memory is written, so the refused file is read on from its end, and
    /// a later line is read.
    #[test]
    fn a_memory_that_cannot_be_written_at_the_choice_of_a_file_stops_the_reads() {
        let mut world = World::new("import-memory-unwritable-chosen", &["p-one"]);
        let session = world.session("p-one");
        let other = other_read(&mut world);
        let copy = world.session("p-three");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&session, &copy).unwrap();
        std::fs::remove_file(&session).unwrap();
        world.grants.grant(&copy);
        append(&copy, &n(&copy, 2));
        append(&other, &n(&other, 2));
        let beside = unwritable(&world);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 0), "{said:?}");
        assert!(
            said.iter()
                .any(|line| line.contains("memory of the import cannot be written")),
            "{said:?}"
        );
        std::fs::remove_dir(&beside).unwrap();
        world.grants.take(&copy);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (1, 1), "{said:?}");
        append(&copy, &n(&copy, 3));
        assert_eq!(world.tick().0, 1);
        assert_eq!(
            world.lines(),
            [n(&session, 1), n(&other, 1), n(&other, 2), n(&copy, 3)].concat()
        );
    }

    /// A judgement of the system that refuses the reads of `path` from its `from`-th judgement of a
    /// read on while `on`, and reads the file then as another account's.
    struct Late {
        looks: folders::Looks,
        path: PathBuf,
        from: u32,
        reads: Cell<u32>,
        on: Cell<bool>,
    }

    impl Judge for Late {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if self.on.get() && matches!(what, What::Read | What::After) && path == self.path {
                self.reads.set(self.reads.get() + 1);
                if self.reads.get() >= self.from {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "another account took it, as a test",
                    ));
                }
            }
            self.looks.judge(handle, path, what)
        }

        fn owned(&self, handle: &Handle, _: &Path) -> bool {
            !self.on.get() && handle.owned().unwrap_or(true)
        }
    }

    /// Half A L1 of the review of #415, P5. A judgement that refuses a read after a part of it was
    /// kept, where the file then reads as another account's, keeps the session marked: the binding
    /// that the read moves keeps the mark, and the next read reads on from the end.
    #[test]
    fn a_refusal_after_a_part_kept_keeps_the_session_marked() {
        // Lines enough for several parts, so that some judgement of a read after the first part
        // refuses a later one.
        let pad = "x".repeat(1000);
        let mut kept_some = false;
        for from in 2..=6 {
            let home = Home::new(&format!("import-late-refusal-{from}")).unwrap();
            let projects = home.folder().join("projects");
            let session = projects.join("p-one").join(SESSION);
            std::fs::create_dir_all(session.parent().unwrap()).unwrap();
            std::fs::write(&session, n(&session, 1)).unwrap();
            assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
            let mut kept = Lines::default();
            let judge = Late {
                looks: folders::Looks::default(),
                path: session.clone(),
                from,
                reads: Cell::new(0),
                on: Cell::new(false),
            };
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut kept).unwrap();
            assert_eq!(importer.tick_by(&mut kept, &judge).parts, 1);
            let more: Vec<u8> = (2..3000)
                .flat_map(|k| line(&session, &format!(",\"n\":{k},\"pad\":\"{pad}\"")))
                .collect();
            append(&session, &more);
            judge.on.set(true);
            let refused = importer.tick_by(&mut kept, &judge);
            judge.on.set(false);
            kept_some |= refused.parts > 0;
            append(&session, &n(&session, 9999));
            let after = importer.tick_by(&mut kept, &judge);
            assert_eq!(
                (after.parts, read_on(&after.said)),
                (0, 1),
                "{from}: {:?}",
                after.said
            );
        }
        assert!(kept_some, "no refusal came after a part kept");
    }

    /// Half A L5 of the review of #415. A file whose first part names no session is read for its
    /// session once, and then again only where its length changed, or on the tick of its key among
    /// the ticks of a minute, as the head of a file is read: a tick that finds it unchanged reads
    /// none of it.
    #[test]
    fn a_file_whose_lines_name_no_session_is_tried_again_only_when_it_changes() {
        let mut world = World::new("import-nameless", &[]);
        let session = world.projects.join("p-one").join(SESSION);
        std::fs::create_dir_all(session.parent().unwrap()).unwrap();
        let snapshot = b"{\"type\":\"file-history-snapshot\"}\n";
        std::fs::write(&session, snapshot).unwrap();
        let mut reads = Vec::new();
        for _ in 0..=HEAD_TICKS {
            let ticked = world.importer.tick_by(&mut world.kept, &world.grants);
            assert_eq!(ticked.parts, 0, "{:?}", ticked.said);
            reads.push(ticked.read > 0);
        }
        assert!(reads[0], "{reads:?}");
        assert_eq!(reads.iter().filter(|read| **read).count(), 2, "{reads:?}");
        append(&session, &n(&session, 1));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), [&snapshot[..], &n(&session, 1)].concat());
    }
}
