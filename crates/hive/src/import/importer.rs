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
//! # The sessions beside the list
//!
//! The daemon may name sessions whose transcripts the importer follows also where their folder is not on
//! the list ([`Importer::follow_alone`]): those that Hive launched, each with the folder of the
//! transcripts of its profile. Of such a folder the walk gives the files of these sessions and of their
//! workers, and of no other ([`walk::alone`]), and all that this page says of a transcript holds for them: the judgements,
//! the marks and the read. Where the folder is on the list, the list decides. What such a folder keeps
//! back is said of its sessions and their workers alone, so nothing of it makes the importer unsure of another
//! session. A folder that is not there yet is made by the harness, and is said of nobody. The daemon also
//! names each folder there that does not open or list, as one of these sessions may lie in it.
//!
//! The walk passes over everything else there. So where such a folder is marked, it keeps its mark as long as
//! something was passed over under it: the walk of the list hands it on once the folder is listed. Until then
//! each file that is new in it is held back as far as the first look at it finds it written.
//!
//! # The progress in the log
//!
//! The importer writes the event `import.progressed` of a transcript only where its position
//! moved, and then at most once in [`PROGRESS_TICKS`] ticks, a minute, in the batch of a part or
//! alone; at its stop it writes every progress that waits ([`Importer::stop`]). Once for each
//! transcript it does not wait: the first tick that finds nothing new in a transcript whose progress
//! in the log is behind writes it at once. So an import of many transcripts shows as done a tick
//! after it is done, and not up to a minute later. That is at most one event more for each
//! transcript in a run of the importer, and one that grows on every tick waits for its minute. A
//! part whose events hold one of a made id, which a second reading would write again under another
//! id, carries its progress in its batch whatever the time, so that the progress in the log never
//! lies before such a part. So a start after a stop goes on from where the import stood, and a start
//! after a crash reads again at most a minute of lines of each transcript, whose events all have
//! keyed ids, which the store holds once. So does a start after a stop whose keeper left the progress
//! of a transcript for later. The events of the kind grow with the minutes in which a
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
//! a stopping store, ends the tick, and the next one tries again from what the importer holds. A
//! keeper may also leave one transcript for later ([`NotNow`]): the tick then reads nothing more of
//! that file and goes on with the others, and a later tick asks the keeper once more, from the
//! part that it did not take. To ask is to read that part again, with the head of the file, and for
//! the choice of a file its first part too. A part is as long as its longest line may be. Of a marked
//! file it is to count again every line that is passed over, down to its end. So each of the first [`HEAD_TICKS`] ticks asks, and from then on one in [`HEAD_TICKS`], each such transcript on
//! a tick of its own.
//!
//! A file that did not grow, and of which nothing was left so, costs a tick no read: its head is read
//! on one tick in [`HEAD_TICKS`], each transcript on a tick of its own among them, so that a file
//! replaced by another of the same length is read again within a minute.
//!
//! The judgements keep the answer of their look over the accounts of the user database for
//! [`PROGRESS_TICKS`] ticks ([`folders::Looks`]), so that a tick makes no look for each folder.
//!
//! These counts stand for time, a tick for each [`TICK`]. So a look that follows a tick with no pause between the two, as
//! the keeper takes now what it left on it, is asked for as one that counts for no tick ([`Importer::look_again`]).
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
//! A transcript that another program holds, so that it does not open or its bytes do not read
//! ([`handle::held`](super::handle::held)), waits. Its judgement is made beside that program, on a
//! handle that asks for its rights alone ([`Handle::beside`]), and where it passes nothing is refused,
//! marked or passed over: it is said once, the other transcripts are read, its session takes no other
//! file meanwhile, and a later tick reads it whole. Where the judgement refuses it, or its rights do
//! not read either, as under an oplock, it is refused, so that no other account hides a grant behind
//! such a hold. A program can come to hold the folder of a transcript as well, after the walk looked
//! into it: the read then asks of that folder what the walk asks of a held one
//! ([`walk::held_by_the_user`]). Where nobody but a program of the user or of the system can hold it,
//! the transcript waits as well, and otherwise it is refused.
//!
//! # What a tick holds open
//!
//! A tick holds one transcript open at a time, whatever the number of transcripts: a read of
//! another closes the one before it first. So the choice of the files of new sessions, which tries
//! each of them, and the reads after it need no more open files for a folder of many transcripts
//! than for one. A transcript that is read again after another was read is opened again, and each
//! opening asks all that the first one asked: the entry is opened as itself under its folder and
//! through no link, its identity is the one that the walk found, and the judgement of its owner and
//! its rights passes before the first read. A file that was put in its place meanwhile has another
//! identity and is not read, and one that was cut meanwhile gives fewer bytes, as it does under a
//! handle that stays open. Beside the transcript a tick holds the folders on the way down of its
//! walk ([`walk`]).
//!
//! The system can still have no open file or no memory left for the daemon, as where its
//! connections took them all. That says nothing of a transcript or of a folder
//! ([`handle::wanting`](super::handle::wanting)), so it refuses none and marks none. The tick ends
//! there, with what it read before, and says so each time, and the next one goes on. Where the
//! walks end so, the tick keeps what they saw refused, and binds, hands on and reads nothing, as
//! what they did not reach may lie anywhere.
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
//! # The marks of an older build
//!
//! A build before this one held every transcript of a tick open and took an open that failed for
//! want of open files for a refusal, so it marked files that nothing was wrong with. It read them
//! on from their ends, and where it had read nothing of them before, it made a progress that the
//! store refuses, with bytes and no line, and ended every tick there. Its memory does not say why a
//! mark was set, and is known by the member that it lacks ([`super::memory`]). So each of its marks
//! is doubted until a tick finds the file, but the mark of a folder and one that a folder handed
//! on which is marked still.
//!
//! A doubted mark goes only where every look that could have set it found of the file what stands
//! there now, so that no refusal of it can have been right. The first tick that finds the file asks
//! three things for that:
//!
//! - that the file was last changed in any way, written, given other rights, renamed or linked
//!   ([`Handle::changed`]), before the first folder of the home was listed
//!   ([`handle::first_listed`](super::handle::first_listed)), as no look of an importer in this home
//!   was before that;
//! - that it lies on the volume of the home, whose clock wrote both times;
//! - and where its group may write it, that the accounts did not change since either
//!   ([`Judge::accounts_changed`]): whether that group is the user alone is a judgement of the
//!   accounts, and an account that leaves the group changes nothing on the file.
//!
//! A refusal of a folder over the file may have set the mark as well, and the folder may have been
//! mended since. The file itself was then what it is now, its rights among it, so no other account
//! could write into it: it holds what the user wrote. What another account wrote before the first
//! listing it wrote under a grant that no look saw, a limit of the promise.
//!
//! Such a file loses its marks and is read from where the log
//! says it was read. Where the log says that it was read to its end, and holds fewer lines handed
//! on than the file has, the rest was passed over: the progress goes back to the line after the
//! last that was handed on, whose resume the log still holds, and it is written so before anything
//! is read, so that no event comes twice.
//!
//! Every other doubted mark stays, as a refusal may have set it: that of a file that changed since,
//! or on another volume, or by an account that did; each on Windows, which has no such limit of open
//! files; and each where the system does not tell one of the times, or the home was put here by a
//! copy. Such a file is read on from its end, as the file of any mark is.
//!
//! Three things are not seen: a change of accounts that a directory service keeps, which is in no
//! file here; a clock that was set back, which makes a later change look like an earlier one; and a
//! folder `import` of the home that alone was made anew by a copy, whose birth is then no first
//! listing.
//!
//! # A folder that another program holds
//!
//! On Windows a program can hold a folder too, so that it does not open to be listed, as an
//! indexer, a scanner or a backup of the user's own does for a moment. Nothing under it is found
//! meanwhile, and a right that another account gets on something under it is not seen. So the
//! importer waits for it, with no mark, only where nobody but a program of the user or of the
//! system can be the one that holds it, as the walk says ([`walk`]), and for [`HELD_MOST`] at most
//! by its clock, from the first look that found it held to one that finds it open or gone, or its
//! listed folder away or off the list: a tick that does not come to it, as the folder above it is
//! held or refused, ends no hold. It says once that the folder waits. A session whose bound file
//! lies under it keeps its binding and takes no other file, a marked folder over it keeps its mark,
//! and the readers learn of the transcripts that it hides that they are not looked at yet. The
//! first look after the hold judges the folder and everything under it as any look does, before a
//! byte of it is read, and what was written meanwhile is read then.
//!
//! A folder that is held for longer, and one that another account could hold, is refused and marked
//! as any refused folder is, and what is written under it until it passes again is passed over.
//! So is one that was held as the machine went to sleep and is held still at the first look after
//! it, where the sleep took longer than that: the clock went on. Three things are not seen: that an
//! account whose right to list the folder was taken away holds it still by a handle from before;
//! that a hold went on through a stop and a start, as the time of its first look is not kept in the
//! home; and a transcript under it that no session was bound to, so that another file of its session
//! elsewhere is taken. And holds that are let go between two looks, so that no look finds the
//! folder free, count as one hold.
//!
//! # From where a file may be shown
//!
//! After each tick the importer leaves which file it bound to each transcript, for the readers of
//! the daemon that show one ([`super::find`]). A mark that a tick sets reaches them with the write of
//! the memory, before the tick reads any transcript and also where it ends early. With the file goes
//! the byte from which its lines may be shown, which the memory keeps with the binding: a line that
//! starts before it may be another account's, for the reason that a marked file is read on from its
//! end.
//!
//! - a file that no mark ever stood on is shown from its start, and so is one whose mark of an
//!   older build is let go, as no look that could refuse it was before what it holds;
//! - a read that takes a mark away moves the byte to the end of what the file held, where the
//!   importer read on: any line before it may be another account's, one that was read before the
//!   mark as well, since what may write a file may change what it holds. The byte stays there while
//!   the file is read on;
//! - a file that takes the session over from another takes its byte with it, though no further than
//!   its own end, since a copy of the file that the session leaves holds the lines before that byte
//!   too. A copy that a tick takes over while it is still written is shorter than that byte, so the
//!   byte is its end then, and the lines that the copy gets after it are shown. Where its first
//!   line is another than that of the file before, it is no copy, and it is shown from its start, as
//!   it is read from there. The file that the session leaves is marked, so where it takes its
//!   session back the byte is its end then;
//! - a file that was cut, or whose first line changed, and that is read again from its start keeps
//!   its byte, though no further than its end when the tick found it so. The importer hands its
//!   lines on again, but nothing says that those that stood before the byte went. What was written
//!   after that end is new. The cost falls on lines of the user: those that a file written again
//!   from its start holds before the byte are not shown.
//!
//! A memory of a build before this byte says nothing of a file that it read on from its end after a
//! mark. Such a file is shown from its start, with lines that another account may have written while
//! it could.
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
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_adapter::{Observed, Resume};
use hive_claude::transcript::file::{self, Of};
use hive_core::clock::Clock;
use hive_core::id::ExternalId;
use hive_core::time::Timestamp;
use serde_json::Value;
use tokio::sync::oneshot;

use super::find::{Finding, Hold, Place};
use super::folders;
use super::follow::{self, BOUNDS, Files, HEAD_MOST, Look, SameLength};
use super::handle::{Handle, Identity, Kind, Opened, copied, held, wanting};
use super::memory::{Binding, Memory};
use super::progress::{KIND, Progress, Progressed};
use super::walk::{self, Found, Judge, Looked, Refused, Walked, What};
use crate::daemon::ids::read_ids;
use crate::daemon::sources::{Deadline, SystemClock};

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

/// How long a folder that another program holds may wait: one minute, well past what an indexer, a
/// scanner or a backup needs for one folder. A right that another account gets on something under it
/// is not seen meanwhile, so the wait has an end.
pub const HELD_MOST: Duration = Duration::from_secs(60);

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
    /// is kept, and an error where it is not, in which case nothing of it is kept. That error is
    /// [`DaemonStops`] where it takes no part any more since the daemon stops, and [`NotNow`] where
    /// it takes this part at a later tick.
    fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed>;
}

/// Why a keeper takes no part any more while nothing failed: the daemon stops. The tick ends as at any
/// other error of the keeper, and the next start reads the part again, so the importer says that, and no
/// failure of the store.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DaemonStops;

impl fmt::Display for DaemonStops {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the daemon stops")
    }
}

impl std::error::Error for DaemonStops {}

impl From<DaemonStops> for io::Error {
    fn from(stops: DaemonStops) -> Self {
        Self::other(stops)
    }
}

impl DaemonStops {
    /// Whether `error` is this one.
    pub fn is(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Self>())
    }
}

/// Why a keeper takes one part later while nothing failed: what it needs to know for it is not known
/// yet. The parts behind it in the same file wait with it, and no other transcript does. This holds
/// for a part without a line too, which carries a progress alone. Wrapped in another error it is an
/// error like any other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotNow;

impl fmt::Display for NotNow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the part is taken at a later tick")
    }
}

impl std::error::Error for NotNow {}

impl From<NotNow> for io::Error {
    fn from(later: NotNow) -> Self {
        Self::other(later)
    }
}

impl NotNow {
    /// Whether `error` is this one.
    pub fn is(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Self>())
    }
}

/// A transcript of which the keeper left something for later.
struct Waiting {
    /// The tick at which it did so first.
    since: u64,
    /// The file of which it was, where a walk found it last, and the folders above it.
    identity: Identity,
    path: PathBuf,
    above: Vec<Identity>,
}

/// What a tick did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ticked {
    /// The parts that were kept.
    pub parts: u64,
    /// The bytes that the tick read of the transcripts, through their handles.
    pub read: u64,
    /// The transcripts, by their keys, of which the keeper left something for later ([`NotNow`]), also
    /// where it was not asked on this tick. One is named until what was left is taken, or until a look
    /// at the place of its file shows that nothing of it is left there: the file is gone, or it holds no
    /// line for the session any more, or it is refused, or a folder over it is. A look that did not come
    /// about takes none out: another program holds the file or a folder over it, its listed folder is away
    /// or did not read, also where that one lies in a listed folder that is refused, the file was replaced
    /// meanwhile, or the tick ended before. A file that moved into a folder that is not walked counts as
    /// gone, since nobody sees it there. It is named again once the keeper leaves something of it again.
    /// After a start none is named before the keeper was asked for it.
    ///
    /// That a transcript is not named says nothing of its lines. What stood under a refused folder that the user or
    /// the system owns is passed over once the folder passes, as the folder was marked. A folder of another
    /// account, and one whose identity did not read, mark no transcript that has no file yet: its lines are
    /// read then.
    pub left: BTreeSet<String>,
    /// What the importer has to say, each once, but that the tick ended early for want of open files
    /// or memory, which each such tick says.
    pub said: Vec<String>,
}

/// The importer of the transcripts of one harness.
pub struct Importer {
    /// The home, which holds the list of folders.
    home: PathBuf,
    /// The sessions that are followed beside the list, by the folder of their transcripts (the module
    /// doc, The sessions beside the list).
    alone: BTreeMap<PathBuf, BTreeSet<ExternalId>>,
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
    /// The transcripts whose progress did not wait at a tick that found nothing new in them, each
    /// once (the module doc, The progress in the log).
    ended: BTreeSet<String>,
    /// The one memory: the file of each session and the marks.
    memory: Memory,
    /// The memory as its file holds it.
    kept: Memory,
    /// The identities that the memory kept without the time of its birth and that no tick found yet.
    unborn: BTreeSet<Identity>,
    /// When the first folder was listed, where the system tells it
    /// ([`handle::first_listed`](super::handle::first_listed)): no look of an importer in this home
    /// was before it.
    first_listed: Option<u128>,
    /// The volume of the home, where a change time is read ([`handle::volume`](super::handle::volume)).
    volume: Option<u64>,
    /// The files, each with the key of its name, whose lines named another session than their
    /// name: passed over.
    others: BTreeSet<(Identity, String)>,
    /// The files of a session that another file held on the last tick, which it passed over.
    twice: BTreeSet<PathBuf>,
    /// The files whose first part named no session when a tick tried them for their session, each
    /// with its length then: tried again where the length changed or the head is due.
    nameless: BTreeMap<Identity, u64>,
    /// The transcripts of which the keeper left something for later, by their keys ([`Ticked::left`]).
    left: BTreeMap<String, Waiting>,
    /// The ticks so far.
    ticks: u64,
    /// What was said and has not gone right since.
    said: BTreeSet<String>,
    /// The answers of the looks over the accounts that the judgements made, which it forgets every
    /// [`PROGRESS_TICKS`] ticks.
    looks: folders::Looks,
    /// The folders and the transcripts under each listed folder that its last tick passed over.
    refused: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    /// The clock that times how long a folder that another program holds waits, read only while one
    /// is held.
    clock: Arc<dyn Clock>,
    /// The folders that another program holds (the module doc, A folder that another program holds).
    holdings: BTreeMap<Identity, Holding>,
    /// Which file each transcript is, as the last tick left it for the readers beside the
    /// importer.
    places: Hold,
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
        let mut memory = Memory::read(home, harness)?;
        // The readers have the files that the memory names while the log is read.
        let places = Hold::new(home, harness, &memory);
        let bodies = keep.stored(KIND)?;
        let progressed = Progressed::read(harness, &bodies);
        // The memory of an older build is written anew at the first tick, as it differs from this.
        let kept = memory.clone();
        if std::mem::take(&mut memory.older) {
            // A transcript of which something was passed over may have been read on from its end.
            let passed = memory.bindings.iter().filter(|(key, _)| {
                (progressed.0.get(*key)).is_some_and(|progress| progress.skipped > 0)
            });
            let passed: Vec<Identity> = passed.map(|(_, binding)| binding.identity).collect();
            memory.doubted.extend(passed);
        }
        let written = progressed
            .0
            .iter()
            .map(|(key, progress)| (key.clone(), (progress.body(harness, key), None)))
            .collect();
        // Ids that do not read say nothing of the home, but that the system has no room to read them
        // says nothing of them.
        let drawn = match read_ids(home) {
            Ok(ids) => ids.and_then(|ids| ids.node.made_at()),
            Err(error) if wanting(&error) => return Err(error),
            Err(_) => None,
        };
        Ok(Self {
            home: home.to_owned(),
            alone: BTreeMap::new(),
            harness,
            again,
            progressed,
            written,
            ended: BTreeSet::new(),
            kept,
            unborn: memory.unborn(),
            first_listed: super::handle::first_listed(
                home,
                drawn,
                &folders::list_file(home, harness),
            ),
            volume: super::handle::volume(home),
            memory,
            others: BTreeSet::new(),
            twice: BTreeSet::new(),
            nameless: BTreeMap::new(),
            left: BTreeMap::new(),
            ticks: 0,
            said: BTreeSet::new(),
            looks: folders::Looks::default(),
            refused: BTreeMap::new(),
            clock: Arc::new(SystemClock),
            holdings: BTreeMap::new(),
            places,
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

    /// This importer with the clock `clock` in the place of the system's: it times how long a folder
    /// that another program holds waits.
    #[must_use]
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Follows from the next tick on the transcripts of these sessions as well, each set by the folder of
    /// its transcripts, in the place of those named before (the module doc, The sessions beside the list).
    pub fn follow_alone(&mut self, alone: BTreeMap<PathBuf, BTreeSet<ExternalId>>) {
        self.alone = alone;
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

    /// One more look at every transcript right behind a tick. It does all that a tick does and counts for none, however many of
    /// them follow one another: a transcript that was left rests no sooner by it, no progress is due sooner, and the answers of the
    /// looks over the accounts hold as long as they do without it.
    pub fn look_again(&mut self, keep: &mut dyn Keep) -> Ticked {
        let looks = std::mem::take(&mut self.looks);
        let ticked = self.look_by(keep, &looks);
        self.looks = looks;
        ticked
    }

    /// One look at every transcript of the folders on the list, by the judgement that `judge`
    /// gives: every listed folder is walked before any transcript is read.
    pub(super) fn tick_by(&mut self, keep: &mut dyn Keep, judge: &dyn Judge) -> Ticked {
        self.ticks += 1;
        self.look_by(keep, judge)
    }

    /// The same, which counts for no tick.
    fn look_by(&mut self, keep: &mut dyn Keep, judge: &dyn Judge) -> Ticked {
        let mut ticked = self.look(keep, judge);
        ticked.left = self.left.keys().cloned().collect();
        ticked
    }

    /// The look of [`Importer::look_by`], which says all that it did but what is left.
    fn look(&mut self, keep: &mut dyn Keep, judge: &dyn Judge) -> Ticked {
        let mut ticked = Ticked::default();
        let listed = match folders::listed(&self.home, self.harness) {
            Ok(listed) => {
                self.went_right("list");
                listed
            }
            Err(error) if wanting(&error) => {
                ended_early(&mut ticked, &error);
                self.places.keep(false);
                return ticked;
            }
            Err(error) => {
                self.say(
                    &mut ticked,
                    "list",
                    format!("the list of folders to import does not read: {error}"),
                );
                self.places.keep(false);
                return ticked;
            }
        };
        // The sessions beside the list, whose folders are walked behind those of the list.
        let beside: BTreeMap<PathBuf, BTreeSet<ExternalId>> = (self.alone.iter())
            .filter(|(folder, _)| !listed.contains(folder))
            .map(|(folder, sessions)| (folder.clone(), sessions.clone()))
            .collect();
        let mut listed: Vec<(PathBuf, Option<&BTreeSet<ExternalId>>)> =
            listed.into_iter().map(|folder| (folder, None)).collect();
        listed.extend((beside.iter()).map(|(folder, only)| (folder.clone(), Some(only))));
        // What is said of them where their folder keeps them back, by their keys, the folders under
        // which their walk passed something over, and those that a walk of the list entered.
        let mut kept_back: BTreeMap<String, Finding> = BTreeMap::new();
        let mut passed_over: BTreeSet<Identity> = BTreeSet::new();
        let mut entered_listed: BTreeSet<Identity> = BTreeSet::new();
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
        // Why the walks ended early, where the system had no more open files or memory.
        let mut wanting: Option<io::Error> = None;
        // Whether a folder was refused or did not read, so that a transcript may lie in it.
        let mut unsure = false;
        // The folders that another program holds and that the tick waits for.
        let mut waited: BTreeSet<Identity> = BTreeSet::new();
        // Whether one of these lies under a folder of the list.
        let mut waits_listed = false;
        // Their paths, since another folder may stand there than the one that the importer knows.
        let mut waited_at: Vec<PathBuf> = Vec::new();
        // The listed folders that are away or did not read.
        let mut away: Vec<PathBuf> = Vec::new();
        // No look comes to what lies under a folder that is off the list.
        self.let_go(|_, holding| !listed.iter().any(|(folder, _)| *folder == holding.listed));
        for (folder, only) in listed {
            if wanting.is_some() {
                break;
            }
            let topic = format!("folder {}", folder.display());
            let looked = match only {
                None => walk::listed(&folder, judge, walk::Judged::AtTheRead, &marked),
                Some(only) => walk::alone(&folder, only, judge, &marked),
            };
            let of = is_for(only.is_some());
            // Says `finding` of the sessions of a folder beside the list, and gives whether it is one.
            let mut keeps_back = |finding: Finding| {
                let keys = (only.into_iter().flatten()).map(|session| session.as_str().to_owned());
                kept_back.extend(keys.map(|key| (key, finding.clone())));
                only.is_some()
            };
            self.adopt(&looked);
            match looked {
                Looked::Wanting(error) => wanting = Some(error),
                Looked::Walked { mut walked, .. } => {
                    self.went_right(&topic);
                    wanting = walked.wanting.take();
                    for mut under in std::mem::take(&mut walked.refused) {
                        let held = |identity: &Identity| walked.held.contains(identity);
                        if let Some(identity) = under.identity.filter(held) {
                            if self.waits_for(
                                identity,
                                (&folder, &under.path),
                                &under.above,
                                &mut ticked,
                            ) {
                                waited.insert(identity);
                                waits_listed |= !keeps_back(Finding::NotLooked);
                                waited_at.push(under.path);
                                // A marked folder over it keeps its mark.
                                refused_under.push(under.above);
                                continue;
                            }
                            under.error = held_too_long(&under.error);
                        }
                        walked.refused.push(under);
                    }
                    unsure |= !walked.refused.is_empty() && !keeps_back(Finding::NotSure);
                    if only.is_none() {
                        entered_listed.extend(walked.entered.iter().copied());
                    }
                    passed_over.extend(walked.passed_over.iter().copied());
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
                    held,
                    mut error,
                } => {
                    if let Some(identity) = identity.filter(|_| held) {
                        if self.waits_for(identity, (&folder, &folder), &[], &mut ticked) {
                            waited.insert(identity);
                            waits_listed |= !keeps_back(Finding::NotLooked);
                            waited_at.push(folder);
                            continue;
                        }
                        error = held_too_long(&error);
                    }
                    unsure |= !keeps_back(Finding::Refused);
                    match identity {
                        Some(identity) => {
                            refused.insert(identity);
                            if own {
                                self.mark_folder(identity);
                            }
                        }
                        None => refused_at.push(folder.clone()),
                    }
                    let line = format!("the folder {} {of} is refused: {error}", folder.display());
                    self.say(&mut ticked, &topic, line);
                }
                Looked::Unread(error) => {
                    self.let_go(|_, holding| holding.listed == folder);
                    if only.is_some() && error.kind() == io::ErrorKind::NotFound {
                        self.went_right(&topic);
                        away.push(folder);
                        continue;
                    }
                    unsure |= !keeps_back(Finding::NotSure);
                    let line = format!(
                        "the folder {} {of} cannot be read: {error}",
                        folder.display()
                    );
                    self.say(&mut ticked, &topic, line);
                    away.push(folder);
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
        if wanting.is_none() {
            judge.walked();
        }
        // Every transcript found, in the order of the walk, with its listed folder, its key and the
        // reader that opens it where it is read.
        let files: Vec<(usize, &Found)> = walks
            .iter()
            .enumerate()
            .flat_map(|(at, (_, walked))| walked.found.iter().map(move |found| (at, found)))
            .collect();
        let keys: Vec<String> = files.iter().map(|(_, found)| found.of.key()).collect();
        let desk = Desk::default();
        let readers: Vec<Reader<'_>> = files
            .iter()
            .enumerate()
            .map(|(at, (_, found))| Reader::new(at, found, judge, &desk))
            .collect();
        let mut first: BTreeMap<Identity, usize> = BTreeMap::new();
        for (at, (_, found)) in files.iter().enumerate() {
            first.entry(found.identity).or_insert(at);
        }
        if wanting.is_none() {
            self.nameless
                .retain(|identity, _| first.contains_key(identity));
        }
        // The holds that ended: a look found the folder open, or gone, as the tick entered a folder
        // over it and did not find the next one on the way to it. What a tick that ended early did
        // not find may be there.
        let found = |folder: &Identity| {
            entered.contains(folder) || refused.contains(folder) || waited.contains(folder)
        };
        let ended = |folder: &Identity, holding: &Holding| {
            let gone = || {
                let way = holding.above.iter().chain([folder]);
                let mut steps = holding.above.iter().zip(way.skip(1));
                steps.any(|(over, next)| entered.contains(over) && !found(next))
            };
            entered.contains(folder) || (wanting.is_none() && !found(folder) && gone())
        };
        self.let_go(ended);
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
                self.memory.doubted.remove(&binding.identity);
            }
        }
        // Where the walks ended early, what they did not reach is not known: what they saw refused
        // is kept, and nothing is bound, handed on or read.
        if let Some(error) = wanting {
            self.write_memory(&mut ticked);
            ended_early(&mut ticked, &error);
            self.places.keep(unsure);
            return ticked;
        }
        // The sessions whose bound file lies where another program hides it.
        let hidden: BTreeSet<String> = self
            .memory
            .bindings
            .iter()
            .filter(|(key, binding)| {
                !holders.contains_key(*key)
                    && binding.above.iter().any(|folder| waited.contains(folder))
            })
            .map(|(key, _)| key.clone())
            .collect();
        // What the keeper left, by where its file lies now.
        for (at, (_, there)) in files.iter().enumerate() {
            if let Some(left) = self.left.get_mut(&keys[at])
                && left.identity == there.identity
            {
                left.path.clone_from(&there.path);
                left.above.clone_from(&there.above);
            }
        }
        // A folder that another program holds counts by its identity, as it may have another name by now, and
        // by its path, as another one may stand there.
        let is_waited = |left: &Waiting| {
            left.above.iter().any(|folder| waited.contains(folder))
                || waited_at.iter().any(|path| left.path.starts_with(path))
        };
        let is_refused = |left: &Waiting| left.above.iter().any(|folder| refused.contains(folder));
        // A listed folder that is away may lie in another one, which tells of the place only where the walk of it
        // was let down to there.
        let is_walked = |left: &Waiting| {
            walks.iter().any(|(listed, walked)| {
                let mut stops = walked.refused.iter().map(|under| &under.path);
                left.path.starts_with(listed) && !stops.any(|path| left.path.starts_with(path))
            })
        };
        // Those to whose place no look came.
        let is_unwalked = |left: &Waiting| {
            let is_away = away.iter().any(|listed| left.path.starts_with(listed));
            is_waited(left) || (is_away && !is_walked(left))
        };
        // No tick reads what lies under a refused folder, as it reads no refused file, so nothing is left of it,
        // also where another file of its name stands elsewhere.
        self.left
            .retain(|_, left| !is_refused(left) || is_unwalked(left));
        // The others are left where a file is there to be read (below).
        let unwalked: BTreeSet<String> = (self.left.iter())
            .filter(|(_, left)| is_unwalked(left))
            .map(|(key, _)| key.clone())
            .collect();
        // The marks of an older build, before any mark is handed on.
        let settled = self.settle(&first, &readers, keep, &mut ticked);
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
        for &folder in &entered {
            if !self.memory.marked.contains(&folder) {
                continue;
            }
            let handed = self.memory.handed.entry(folder).or_default();
            for &(identity, above, own) in &under {
                if own && above.contains(&folder) && handed.insert(identity) {
                    self.memory.marked.insert(identity);
                    self.memory.doubted.remove(&identity);
                }
            }
            // What the walk for the sessions beside the list passed over has nothing of the mark (the module doc).
            let hides_others = passed_over.contains(&folder) && !entered_listed.contains(&folder);
            if !hides_others && !refused_under.iter().any(|above| above.contains(&folder)) {
                self.memory.marked.remove(&folder);
                self.memory.handed.remove(&folder);
                self.memory.doubted.remove(&folder);
            }
        }
        // The marks are kept before any transcript is read: where they cannot be, the tick reads
        // nothing.
        let mut stalled = !self.write_memory(&mut ticked) || settled.is_err() || desk.wants();
        // 4. The bindings. A session whose bound file is hidden waits for it.
        let located: BTreeSet<String> = holders.keys().chain(&hidden).cloned().collect();
        let chosen = if stalled {
            BTreeMap::new()
        } else if let Some(chosen) =
            self.choose(&files, &keys, &readers, &located, &unwalked, &mut ticked)
        {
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
                // Nothing was chosen for the session on this tick, and what was said of its files stands.
                if self.twice.contains(&found.path) {
                    twice.insert(found.path.clone());
                }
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
        let mut stopped = settled.err();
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
                || self.rests(key)
                || self.left.contains_key(key) && self.memory.doubted.contains(&found.identity)
                || !done.insert(found.identity)
            {
                continue;
            }
            let left = self
                .memory
                .bindings
                .get(key)
                .map(|left| (left.identity, left.from));
            let head = self.head_of(key);
            let marked = self
                .memory
                .bindings
                .get(key)
                .is_some_and(|left| left.marked)
                || self.memory.marked.contains(&found.identity);
            let kept_before = ticked.parts;
            let (through, followed) = if marked {
                self.take_back(&readers[at], keep, found, key, &mut ticked)
            } else {
                self.follow(&readers[at], keep, found, key, taken, &mut ticked)
            };
            let refused = readers[at].own.get();
            if let Some(own) = refused {
                self.refuse(found.identity, own);
            }
            // One that another program holds keeps its mark and waits, and is said once.
            if readers[at].held.get() {
                self.say(&mut ticked, &format!("transcript {key}"), waits(key));
            }
            let mut left_marked = false;
            if through {
                if marked {
                    self.memory.marked.remove(&found.identity);
                }
                // The file that the session leaves is marked: where it takes its session back, it
                // is read on from its end.
                if let Some((left, _)) = left.filter(|(left, _)| *left != found.identity) {
                    left_marked = self.memory.marked.insert(left);
                    self.memory.doubted.remove(&left);
                }
                // From where its lines may be shown (the module doc).
                let from = match left {
                    _ if marked => found.length,
                    Some((left, from)) => {
                        let now = self.head_of(key);
                        let no_copy = left != found.identity
                            && head.is_some()
                            && now.is_some()
                            && head != now;
                        if no_copy { 0 } else { from.min(found.length) }
                    }
                    None => 0,
                };
                // A read that a judgement refused after a part that it kept keeps the session
                // marked.
                self.memory.bindings.insert(
                    key.clone(),
                    Binding {
                        identity: found.identity,
                        hint: found.path.clone(),
                        above: found.above.clone(),
                        marked: refused.is_some(),
                        from,
                    },
                );
            }
            if (refused.is_some() || left_marked) && !self.write_memory(&mut ticked) {
                stalled = true;
            }
            let is_left = followed.as_ref().is_err_and(NotNow::is);
            // It was taken, or looked at: the read came to its end, or a judgement refused it.
            let is_looked_at = followed.is_ok() && (through || refused.is_some());
            if ticked.parts > kept_before || is_looked_at {
                self.left.remove(key);
            }
            if is_left {
                self.leaves(key, found);
            } else if let Err(error) = followed {
                stopped = Some(error);
                break;
            }
            // The system has no more open files or memory: the next tick goes on from here.
            if desk.wants() {
                break;
            }
        }
        // Where a walk came to the place, there has to be a file that is read for the session: none whose
        // lines name another one, and no other than its own where that one was found.
        let there: BTreeSet<&String> = files
            .iter()
            .zip(&keys)
            .filter(|(_, key)| self.left.contains_key(*key))
            .filter(|((_, found), key)| {
                let bound = self.memory.bindings.get(*key).map(|bound| bound.identity);
                let bound = bound.filter(|bound| first.contains_key(bound));
                bound.is_none_or(|bound| bound == found.identity)
                    && !self.others.contains(&(found.identity, (*key).clone()))
            })
            .map(|(_, key)| key)
            .collect();
        self.left
            .retain(|key, _| unwalked.contains(key) || there.contains(key));
        let mut findings = self.findings(
            &walks,
            &files,
            &keys,
            &readers,
            stalled || stopped.is_some() || desk.wants(),
        );
        // A hidden file is not gone, and any other transcript may lie where a program hides it.
        for key in &hidden {
            if let Some(found) = findings.get_mut(key)
                && *found == Finding::Gone
            {
                *found = Finding::NotLooked;
            }
        }
        let rest = if unsure {
            Finding::NotSure
        } else if waits_listed {
            Finding::NotLooked
        } else {
            Finding::NoneListed
        };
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
            } else if !reader.passed.get()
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
            let of = is_for(beside.contains_key(&folder));
            self.said_refused(
                &mut ticked,
                (&folder, of),
                walked.refused,
                transcripts,
                unjudged,
            );
        }
        // It is no whole tick where the marks were not kept.
        let kept = self.write_memory(&mut ticked);
        self.places
            .leave(kept && !stalled, rest, findings, kept_back);
        if let Some(error) = desk.wanting.take() {
            ended_early(&mut ticked, &error);
        }
        if let Some(error) = stopped {
            if DaemonStops::is(&error) {
                let line = "an import stops with the daemon, and the next start reads on";
                self.say(&mut ticked, "stops", line.to_owned());
            } else {
                let line = format!("the store did not take a part of an import: {error}");
                self.say(&mut ticked, "keep", line);
            }
            return ticked;
        }
        self.went_right("keep");
        ticked
    }

    /// The head of the file of the transcript `key` that was read last, where its first line was
    /// whole.
    fn head_of(&self, key: &str) -> Option<follow::Head> {
        self.progressed.0.get(key)?.followed.head.clone()
    }

    /// What this tick found of each transcript ([`super::find`]), by its key, once its reads are
    /// done, of the files `files` that its walks `walks` found, whose keys are `keys` and whose
    /// readers are `readers`. A transcript of which no file is bound, refused or marked is left out,
    /// but one of which a file was found that the tick did not get to, where it ended before the last
    /// of them, as `short` says, that another program holds, or that the keeper left for later.
    fn findings(
        &self,
        walks: &[(PathBuf, Walked)],
        files: &[(usize, &Found)],
        keys: &[String],
        readers: &[Reader<'_>],
        short: bool,
    ) -> BTreeMap<String, Finding> {
        let mut findings: BTreeMap<String, Finding> = BTreeMap::new();
        let listed: Vec<Arc<Path>> = walks
            .iter()
            .map(|(folder, _)| Arc::from(folder.as_path()))
            .collect();
        for (((at, found), key), reader) in files.iter().zip(keys).zip(readers) {
            let Some(binding) = self.memory.bindings.get(key) else {
                // No file of the session was bound yet.
                if self.memory.marked.contains(&found.identity) || reader.refused.borrow().is_some()
                {
                    findings.insert(key.clone(), Finding::Refused);
                } else if short || reader.held.get() || self.left.contains_key(key) {
                    findings.entry(key.clone()).or_insert(Finding::NotLooked);
                }
                continue;
            };
            // The bound file where the importer reads it: under a name of its session, and with no
            // line that names another. The first of its names in the walk is taken.
            if binding.identity != found.identity
                || findings.contains_key(key)
                || self.others.contains(&(found.identity, key.clone()))
            {
                continue;
            }
            let folder = &listed[*at];
            if let Ok(under) = found.path.strip_prefix(folder) {
                let place = Place {
                    listed: Arc::clone(folder),
                    under: Arc::from(under),
                    identity: found.identity,
                    from: binding.from,
                };
                findings.insert(key.clone(), Finding::At(place));
            }
        }
        // A transcript that did not open or read at the walk, by its name.
        for refused in walks
            .iter()
            .flat_map(|(_, walked)| &walked.refused_transcripts)
        {
            if let (Some(name), Some(folder)) = (refused.path.file_name(), refused.path.parent())
                && let Some(of) = walk::transcript_of(name, folder)
                && !self.memory.bindings.contains_key(&of.key())
            {
                findings.insert(of.key(), Finding::Refused);
            }
        }
        for key in self.marked() {
            findings.insert(key.clone(), Finding::Refused);
        }
        for key in self.memory.bindings.keys() {
            findings.entry(key.clone()).or_insert(Finding::Gone);
        }
        findings
    }

    /// The keys of the sessions that are bound to a file and marked, or whose file is.
    fn marked(&self) -> impl Iterator<Item = &String> {
        self.memory
            .bindings
            .iter()
            .filter(|(_, binding)| binding.marked || self.memory.marked.contains(&binding.identity))
            .map(|(key, _)| key)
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

    /// Looks at the doubted files that this tick found, `first` by their identities among
    /// `readers` (the module doc, The marks of an older build): one on the volume of the home whose
    /// judgement rests on nothing that changed since the first folder was listed loses its marks, and goes back to the line after the last that was
    /// handed on; any other keeps them, and is doubted no more. One that is gone waits for a later
    /// tick, and one that does not open or that its judgement refuses is marked by this look, as at
    /// a read. One whose progress the keeper leaves for later is doubted until then, is asked for as any
    /// other that it left, and nothing of it is read before. Where it grows meanwhile it is one that
    /// changed. A refusal of the keeper is the error.
    fn settle(
        &mut self,
        first: &BTreeMap<Identity, usize>,
        readers: &[Reader<'_>],
        keep: &mut dyn Keep,
        ticked: &mut Ticked,
    ) -> io::Result<()> {
        let doubted: Vec<(Identity, usize)> = self
            .memory
            .doubted
            .iter()
            .filter_map(|file| Some((*file, *first.get(file)?)))
            .collect();
        'files: for (file, at) in doubted {
            let reader = &readers[at];
            // A marked folder over it hands it its own mark.
            if (reader.found.above.iter()).any(|folder| self.memory.marked.contains(folder)) {
                continue;
            }
            let changed = reader.changed();
            if let Some(own) = reader.own.get() {
                self.refuse(file, own);
                continue;
            }
            let Ok(changed) = changed else {
                if reader.desk.wants() {
                    return Ok(());
                }
                continue;
            };
            let before = changed
                .zip(self.first_listed)
                .is_some_and(|(changed, listed)| changed < listed);
            if before && self.volume == Some(file.volume) {
                let keys: Vec<String> = self
                    .memory
                    .bindings
                    .iter()
                    .filter(|(_, binding)| binding.identity == file)
                    .map(|(key, _)| key.clone())
                    .collect();
                if keys.iter().any(|key| self.rests(key)) {
                    continue;
                }
                for key in &keys {
                    match self.go_back(reader, keep, key, ticked) {
                        // The doubt stays, and a later tick settles it.
                        Err(error) if NotNow::is(&error) => {
                            self.leaves(key, reader.found);
                            continue 'files;
                        }
                        went => went?,
                    }
                    if reader.desk.wants() {
                        return Ok(());
                    }
                    if let Some(own) = reader.own.get() {
                        self.refuse(file, own);
                        continue 'files;
                    }
                }
                self.memory.marked.remove(&file);
                for key in &keys {
                    if let Some(binding) = self.memory.bindings.get_mut(key) {
                        binding.marked = false;
                        binding.from = 0;
                    }
                }
            }
            self.memory.doubted.remove(&file);
        }
        Ok(())
    }

    /// Takes the progress of the transcript `key`, which `files` reads, back to the line after the
    /// last that was handed to the adapter, where the rest of the file was passed over from there to
    /// its end: the resume of the log is that of this line. An older build counted the lines that
    /// it handed on alone, so the line is the one after as many of them. A progress whose counts say
    /// anything else stays as it is. It is written at once, and a refusal of the keeper is the
    /// error.
    fn go_back(
        &mut self,
        files: &Reader<'_>,
        keep: &mut dyn Keep,
        key: &str,
        ticked: &mut Ticked,
    ) -> io::Result<()> {
        let Some(before) = self.progressed.0.get(key).cloned() else {
            return Ok(());
        };
        let path = &files.found.path;
        if before.skipped == 0 || before.followed.read != files.found.length {
            return Ok(());
        }
        let longest = u64::try_from(BOUNDS.line).unwrap_or(u64::MAX);
        let length = files.found.length;
        let Some((read, passed)) = after_lines(files, path, before.lines, length, longest) else {
            return Ok(());
        };
        let Some(skipped) = before.skipped.checked_sub(passed).filter(|_| passed > 0) else {
            return Ok(());
        };
        let mut progress = before.clone();
        progress.followed.read = read;
        progress.skipped = skipped;
        self.progressed.0.insert(key.to_owned(), progress);
        if let Err(error) = self.write_waiting(keep, key, true) {
            self.progressed.0.insert(key.to_owned(), before);
            return Err(error);
        }
        ticked.said.push(format!(
            "the transcript {key} at {} is read on from {}, where an earlier build passed over {}, {}, as it took a want of open files for a refusal",
            path.display(),
            counted(read, "byte", "bytes"),
            counted(files.found.length - read, "byte", "bytes"),
            counted(passed, "line", "lines")
        ));
        Ok(())
    }

    /// Whether the folder of the identity `folder` at `path`, under the listed folder `listed` and the
    /// folders `above`, which a look of the tick found held by a program of the user or of the
    /// system, waits: for [`HELD_MOST`] from the first look that found it so, which says it. A clock
    /// that was set back begins that time anew.
    fn waits_for(
        &mut self,
        folder: Identity,
        (listed, path): (&Path, &Path),
        above: &[Identity],
        ticked: &mut Ticked,
    ) -> bool {
        let now = self.clock.now();
        let holding = self.holdings.entry(folder).or_insert_with(|| Holding {
            listed: listed.to_owned(),
            path: path.to_owned(),
            above: above.to_vec(),
            since: now,
        });
        holding.since = holding.since.min(now);
        let waits = now
            .since(holding.since)
            .is_none_or(|held| u128::from(held.as_millis()) <= HELD_MOST.as_millis());
        if waits {
            let topic = held_topic(&holding.path);
            let line = format!(
                "the folder {} waits, as another program holds it: what lies under it is read once that program lets it go",
                path.display()
            );
            self.say(ticked, &topic, line);
        }
        waits
    }

    /// Forgets each hold of a folder that `ended` says ended: a hold after it begins its own time and
    /// is said again.
    fn let_go(&mut self, ended: impl Fn(&Identity, &Holding) -> bool) {
        for (_, held) in self
            .holdings
            .extract_if(.., |folder, holding| ended(folder, holding))
        {
            self.said.remove(&held_topic(&held.path));
        }
    }

    /// A folder that a tick refused, which the user or the system owns: marked anew, so that its
    /// next pass hands its mark to every file under it again.
    fn mark_folder(&mut self, folder: Identity) {
        self.memory.marked.insert(folder);
        self.memory.doubted.remove(&folder);
        self.memory.handed.remove(&folder);
    }

    /// A file that a judgement at a read refused: marked where the user or the system owns it, and
    /// each session that is bound to it is marked.
    fn refuse(&mut self, file: Identity, own: bool) {
        self.memory.doubted.remove(&file);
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
    /// reads nothing more, and the next tick tries again. The readers learn of each marked session
    /// here, before the write, so that none is shown while the tick goes on, nor where it ends early.
    fn write_memory(&mut self, ticked: &mut Ticked) -> bool {
        if self.memory == self.kept {
            return true;
        }
        self.places.refuse(self.marked());
        match self.memory.write(&self.home, self.harness) {
            Ok(()) => {
                self.kept = self.memory.clone();
                self.went_right("memory");
                true
            }
            Err(error) if wanting(&error) => {
                ended_early(ticked, &error);
                false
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
    /// session is chosen. One that another program holds waits, and the session with it, so that no
    /// later file is taken for it. Where none is chosen after a look at each, nothing of the session waits
    /// for the keeper any more, but where one may lie in a folder to which no walk came: those of
    /// `unwalked`. A refusal is kept at once, and `None` where it cannot be, or
    /// where the system has no more open files or memory: the tick reads nothing more.
    fn choose(
        &mut self,
        files: &[(usize, &Found)],
        keys: &[String],
        readers: &[Reader<'_>],
        found: &BTreeSet<String>,
        unwalked: &BTreeSet<String>,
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
            if self.rests(key) {
                continue;
            }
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
            let mut is_unsure = unwalked.contains(key);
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
                    Err(_) if readers[at].desk.wants() => return None,
                    // A refusal is said with the folders that the tick passed over.
                    Err(_) if readers[at].refused.borrow().is_some() => {
                        self.refuse(file.identity, readers[at].own.get().unwrap_or(true));
                        if !self.write_memory(ticked) {
                            return None;
                        }
                    }
                    // No look at it came about. A file that went is passed.
                    Err(error) => {
                        is_unsure = true;
                        if error.kind() == io::ErrorKind::NotFound {
                            continue;
                        }
                        let topic = format!("transcript {key}");
                        if readers[at].held.get() {
                            self.say(ticked, &topic, waits(key));
                            break;
                        }
                        let line = format!("the transcript {key} cannot be followed: {error}");
                        self.say(ticked, &topic, line);
                    }
                }
            }
            if !is_unsure && !chosen.contains_key(key) {
                self.left.remove(key);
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
            if let Err(error) = self.write_waiting(keep, &key, true)
                && !NotNow::is(&error)
            {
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
        progress.lines = progress.lines.saturating_add(lines);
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
    /// refusal of the keeper, or that it left a part for later, as the error.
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
        let (mut gone, mut failed, mut ended, mut later) = (false, false, false, false);
        let topic = format!("transcript {key}");
        let is_left = self.left.contains_key(key);
        let same = if taken || is_left || (self.ticks + spread(key)).is_multiple_of(HEAD_TICKS) {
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
                    ended = !gone;
                    // A file whose length alone was looked at may not open still.
                    if gone || files.passed.get() {
                        self.went_right(&topic);
                    }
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
                                lines: before.lines.saturating_add(lines).saturating_add(passed),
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
                        (Err(error), _) if NotNow::is(&error) => {
                            later = true;
                            break Ok(());
                        }
                        (Err(error), _) => break Err(error),
                    }
                }
                Err(error) => {
                    failed = true;
                    // A refusal of a judgement is said with the folders that the tick passed over,
                    // a want of open files at the end of the tick, and a hold after this read.
                    if files.refused.borrow().is_none() && !files.desk.wants() && !files.held.get()
                    {
                        let line = format!("the transcript {key} cannot be followed: {error}");
                        self.say(ticked, &topic, line);
                    }
                    break Ok(());
                }
            }
        };
        // A read goes through where it kept a part, or where it ended clean: not where a judgement
        // refused it, its lines named another session, the file went, it could not be read, or the
        // keeper refused its first part or left it for later. A read that did not end clean moves the
        // progress no further than its last part kept.
        let passed_over = files.refused.borrow().is_some() || self.others.contains(&other);
        let clean = !passed_over && !later && kept.is_ok() && !gone && !failed;
        if clean {
            self.progressed.0.insert(key.to_owned(), progress);
        } else if kept_parts > 0 {
            self.progressed.0.insert(key.to_owned(), last_kept);
        }
        let through = clean || kept_parts > 0;
        // A tick that read a part does not say that the transcript is at its end: one that grows on
        // every tick waits for its minute.
        let first_end = ended && kept_parts == 0 && !self.ended.contains(key);
        let written = kept
            .and_then(|()| self.write_waiting(keep, key, first_end))
            .map(|wrote| {
                if first_end && wrote {
                    self.ended.insert(key.to_owned());
                }
            });
        let written = if later {
            written.and(Err(NotNow.into()))
        } else {
            written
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

    /// The keeper left something of the transcript `key`, whose file is `found`, for later.
    fn leaves(&mut self, key: &str, found: &Found) {
        let since = self.left.get(key).map_or(self.ticks, |left| left.since);
        let left = Waiting {
            since,
            identity: found.identity,
            path: found.path.clone(),
            above: found.above.clone(),
        };
        self.left.insert(key.to_owned(), left);
    }

    /// Whether nothing of the transcript `key` is read on this tick, since the keeper left it a while
    /// ago (the module doc, how much a tick reads).
    fn rests(&self, key: &str) -> bool {
        let is_long = |left: &Waiting| self.ticks.saturating_sub(left.since) >= HEAD_TICKS;
        self.left.get(key).is_some_and(is_long)
            && !(self.ticks + spread(key)).is_multiple_of(HEAD_TICKS)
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
    /// log, and where it is due or may not wait, as `now` says. Whether it wrote it.
    fn write_waiting(&mut self, keep: &mut dyn Keep, key: &str, now: bool) -> io::Result<bool> {
        let Some(progress) = self.progressed.0.get(key) else {
            return Ok(false);
        };
        let body = progress.body(self.harness, key);
        if self
            .written
            .get(key)
            .is_some_and(|(written, _)| *written == body)
        {
            return Ok(false);
        }
        if !now && !self.due(key) {
            return Ok(false);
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
        Ok(true)
    }

    /// Says once each folder under the listed folder `folder` that its walk passed over, and each
    /// transcript under it that a judgement refused, until a tick of `folder` no longer passes it
    /// over: the walk entered the folder, a judgement passed the transcript, or it is gone, or the
    /// walk passed over a folder above it. A transcript refused before that the tick found and did
    /// not judge, of `unjudged`, stays as it stood. `of` says what the folder is for ([`is_for`]).
    fn said_refused(
        &mut self,
        ticked: &mut Ticked,
        (folder, of): (&Path, &str),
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
                "the folder {} under the folder {} {of} is passed over, with everything under it: {}",
                under.path.display(),
                folder.display(),
                under.error
            );
            self.say(ticked, &format!("under {}", under.path.display()), line);
        }
        for transcript in transcripts {
            let line = format!(
                "the transcript {} under the folder {} {of} is passed over: {}",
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

/// A folder that another program holds, as the looks of the importer found it.
struct Holding {
    /// The listed folder whose walk found it, which it may be itself.
    listed: PathBuf,
    /// Where it lay when a look first found it held.
    path: PathBuf,
    /// The identities of the folders above it then, from the listed folder to the one that holds it:
    /// none for a listed folder.
    above: Vec<Identity>,
    /// When that was.
    since: Timestamp,
}

/// The topic of what the importer says of the folder at `path` while it waits for the program that
/// holds it ([`Importer::say`]).
fn held_topic(path: &Path) -> String {
    format!("held {}", path.display())
}

/// What a folder is for, in the words of a line that names it: one of the sessions `beside` the list, or a
/// listed one.
fn is_for(beside: bool) -> &'static str {
    if beside {
        "of the conversations of sessions that Hive launched"
    } else {
        "to import"
    }
}

/// Why a folder that did not open with `error` is refused after the wait for the program that holds
/// it.
fn held_too_long(error: &io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("another program holds it for longer than a minute: {error}"),
    )
}

/// What the importer says of the transcript `key` where another program holds its file.
fn waits(key: &str) -> String {
    format!(
        "the transcript {key} waits, as another program holds it: it is read once that program lets it go"
    )
}

/// Says in `ticked`, once, that the tick ended early with `error`, as the system has no more open
/// files or memory for the daemon. Each such tick says it: the daemon takes a tick that says nothing
/// for a look at every transcript.
fn ended_early(ticked: &mut Ticked, error: &io::Error) {
    let line = format!(
        "the import ended this look early and goes on at the next, as the system gave no more open files or memory: {error}"
    );
    if !ticked.said.contains(&line) {
        ticked.said.push(line);
    }
}

/// What the readers of one tick share.
#[derive(Default)]
struct Desk {
    /// The one transcript that the tick holds open, by its place among the files of the tick: a
    /// read of another closes it first.
    open: RefCell<Option<(usize, Handle)>>,
    /// Why the tick ends early, where the system had no more open files or memory for a read.
    wanting: RefCell<Option<io::Error>>,
}

impl Desk {
    /// Whether the system had no more open files or memory for a read of the tick.
    fn wants(&self) -> bool {
        self.wanting.borrow().is_some()
    }
}

/// A transcript that a walk found, as the follower reads it: its length as the walk found it, and
/// its bytes through a handle that is opened again as itself where the tick does not hold it open
/// ([`Handle::at`], [`Desk::open`]). The handle reads only where it holds the file that the walk found, by its identity: a file that
/// is gone, or another that took its name, is gone to the follower. Each handle is judged before its
/// first read and after each read, and a judgement that refuses is the error of the read, so that
/// nothing read before it is handed on.
struct Reader<'a> {
    /// Its place among the files of the tick.
    at: usize,
    /// The transcript.
    found: &'a Found,
    /// The judgement of its handles.
    judge: &'a dyn Judge,
    /// What the readers of the tick share.
    desk: &'a Desk,
    /// Whether a handle of it passed a judgement.
    passed: Cell<bool>,
    /// The bytes read through the handle.
    read: Cell<u64>,
    /// The refusal of a judgement of the handle, where one refused it.
    refused: RefCell<Option<io::Error>>,
    /// Whether the user or the system owns the file, read where a judgement refused it.
    own: Cell<Option<bool>>,
    /// Whether another program held the file at the last open or read of it, so that it waits.
    held: Cell<bool>,
}

impl<'a> Reader<'a> {
    /// The reader of `found`, at `at` among the files of the tick, judged by `judge`, not opened
    /// yet.
    fn new(at: usize, found: &'a Found, judge: &'a dyn Judge, desk: &'a Desk) -> Self {
        Self {
            at,
            found,
            judge,
            desk,
            passed: Cell::new(false),
            read: Cell::new(0),
            refused: RefCell::new(None),
            own: Cell::new(None),
            held: Cell::new(false),
        }
    }

    /// Keeps `error` for the tick where it says that the system has no more open files or memory,
    /// which is no refusal, and gives it back. Whether it was one is what [`Desk::wants`] says.
    fn want(&self, error: io::Error) -> io::Error {
        if wanting(&error) {
            *self.desk.wanting.borrow_mut() = Some(copied(&error));
        }
        error
    }

    /// Judges `handle` as the handle that reads the transcript, before its first read or after a
    /// read as `what` says, and keeps a refusal: a judgement that does not read refuses it too, but
    /// where the system has no more open files or memory for it.
    fn judged(&self, handle: &Handle, what: What) -> io::Result<()> {
        let judged = self.judge.judge(handle, &self.found.path, what);
        if let Err(error) = judged {
            if wanting(&error) {
                return Err(self.want(error));
            }
            *self.refused.borrow_mut() = Some(copied(&error));
            self.own
                .set(Some(self.judge.owned(handle, &self.found.path)));
            return Err(error);
        }
        Ok(())
    }

    /// Opens the transcript as itself and gives its handle where it holds the file that the walk
    /// found, by its identity, and passes its judgement before a read.
    fn opened(&self) -> io::Result<Handle> {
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
        self.passed.set(true);
        Ok(file)
    }

    /// What `read` reads through the handle of the transcript, judged after it. Where the tick
    /// holds another transcript open, that one is closed first and this one is opened. A
    /// transcript that a judgement refused is not opened again.
    fn through<T>(&self, read: impl FnOnce(&Handle) -> io::Result<T>) -> io::Result<T> {
        if let Some(error) = self.refused.borrow().as_ref() {
            return Err(copied(error));
        }
        self.held.set(false);
        let mut open = self.desk.open.borrow_mut();
        if !matches!(&*open, Some((at, _)) if *at == self.at) {
            *open = None;
            *open = Some((self.at, self.opened()?));
        }
        let Some((_, file)) = open.as_ref() else {
            return Err(gone());
        };
        let read = read(file).map_err(|error| {
            // The bytes that another program locked, of a file that opened and was judged.
            self.held.set(held(&error));
            self.want(error)
        })?;
        self.judged(file, What::After)?;
        Ok(read)
    }

    /// Whether the transcript, which did not open with `error`, waits for another program that holds
    /// it: a look beside that program finds the file that the walk found, and its judgement passes; or
    /// the program holds its folder ([`Reader::folder_waits`]). A look that the system has no more open
    /// files or memory for says neither, and is the error.
    fn waits(&self, error: &io::Error) -> io::Result<bool> {
        let path = &self.found.path;
        let (true, Some(folder), Some(name)) = (held(error), path.parent(), path.file_name())
        else {
            return Ok(false);
        };
        let opened = match Handle::listed(folder) {
            Ok(opened) => opened,
            Err(again) if wanting(&again) => return Err(again),
            Err(again) => return self.folder_waits(folder, &again),
        };
        let beside = || {
            let file = opened.beside(name, Kind::File)?;
            if file.identity()? != self.found.identity {
                return Ok(false);
            }
            self.judge.judge(&file, path, What::Read)?;
            Ok(true)
        };
        match beside() {
            Err(again) if wanting(&again) => Err(again),
            looked => Ok(looked.unwrap_or(false)),
        }
    }

    /// Whether the transcript waits for another program that holds its folder `folder`, which did not
    /// open with `error`: the question of the walk to a held folder passes
    /// ([`walk::held_by_the_user`]). Where another folder lies at its path by now, the transcript is
    /// gone from there, which is the error, as a want of open files or memory is.
    fn folder_waits(&self, folder: &Path, error: &io::Error) -> io::Result<bool> {
        // The folder above it, but where it is the listed folder itself.
        let above = match folder.parent() {
            Some(above) if self.found.above.len() > 1 => match Handle::listed_beside(above) {
                Ok(above) => Some(above),
                Err(again) if wanting(&again) => return Err(again),
                Err(_) => return Ok(false),
            },
            _ => None,
        };
        let beside = || Handle::listed_beside(folder);
        match walk::held_by_the_user((folder, error), beside, above.as_ref(), self.judge)? {
            None => Ok(false),
            Some(identity) if self.found.above.last() == Some(&identity) => Ok(true),
            Some(_) => Err(gone()),
        }
    }

    /// When anything last changed on which the judgement of the transcript rests: the file in any
    /// way ([`Handle::changed`]), and the accounts as well where its group may write it
    /// ([`Judge::accounts_changed`]). `None` where one of the times that it takes is not told.
    fn changed(&self) -> io::Result<Option<u128>> {
        self.through(|file| {
            let changed = file.changed()?;
            if !file.group_writes()? {
                return Ok(changed);
            }
            let accounts = self.judge.accounts_changed();
            Ok(changed
                .zip(accounts)
                .map(|(file, accounts)| file.max(accounts)))
        })
    }

    /// The transcript did not open, or its identity did not read, with `error`, for a cause but
    /// that it is not there: it is refused, where a look at it finds the file that the walk found
    /// or finds nothing, with its owner where the look reads it. A look that finds another file, or
    /// none at its path, leaves it gone. An open or a look that failed because the system has no
    /// more open files or memory refuses nothing, and neither does another program that holds a file
    /// whose judgement passes, or its folder ([`Reader::waits`]).
    fn unopened(&self, error: io::Error) -> io::Error {
        if wanting(&error) {
            return self.want(error);
        }
        match self.waits(&error) {
            Ok(true) => {
                self.held.set(true);
                return error;
            }
            Ok(false) => {}
            Err(again) => return self.want(again),
        }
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
            Err(again) if wanting(&again) => return self.want(again),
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
        self.through(|file| {
            let bytes = file.read_at(from, most)?;
            self.read.set(
                self.read
                    .get()
                    .saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX)),
            );
            Ok(bytes)
        })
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

/// The byte after the first `lines` lines of the file at `path` that `files` reads, which is `to`
/// bytes long, and the lines that end between it and `to`. A line of more than `longest` bytes with
/// its end is not among the first, as the follower never handed it on. `None` where a read fails, or
/// the file holds fewer.
fn after_lines(
    files: &dyn Files,
    path: &Path,
    lines: u64,
    to: u64,
    longest: u64,
) -> Option<(u64, u64)> {
    let (mut handed, mut passed) = (0_u64, 0_u64);
    // Where the line that is read begins, and where the last line that was handed on ends.
    let (mut begins, mut after) = (0_u64, 0_u64);
    let mut at = 0_u64;
    while at < to {
        let most = usize::try_from(to - at).map_or(BOUNDS.part, |left| left.min(BOUNDS.part));
        let part = files.read_at(path, at, most).ok()?;
        if part.is_empty() {
            return None;
        }
        for byte in part {
            at += 1;
            if byte != b'\n' {
                continue;
            }
            if handed < lines && at - begins <= longest {
                handed += 1;
                after = at;
                passed = 0;
            } else {
                passed += 1;
            }
            begins = at;
        }
    }
    (handed == lines).then_some((after, passed))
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
    use hive_core::clock::SimulatedClock;
    use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::super::handle::deny_listing;
    use super::super::handle::open::{self, no_more, within};
    #[cfg(target_os = "linux")]
    use super::super::handle::{given_again, in_rounds};
    use super::super::progress::taken;
    #[cfg(target_os = "linux")]
    use super::folders::Users as _;
    use super::*;
    use crate::daemon::ids;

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
            progress(&observed).as_ref().map_or(Ok(()), taken)?;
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

    /// A keeper that takes no part, each time with the error that `why` makes.
    struct TakesNone(fn() -> io::Error);

    impl Keep for TakesNone {
        fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
            Ok(Vec::new())
        }

        fn take(&mut self, _: Part<'_>, _: Progressing) -> io::Result<Observed> {
            Err(self.0())
        }
    }

    /// An import that a stop of the daemon interrupts says that it stops with the daemon, and nothing of
    /// a failure of the store. A part that the store refuses is said as one, also where its reason has
    /// the words of the stop. Either way nothing is lost: the next start reads the part.
    #[test]
    fn an_import_that_stops_with_the_daemon_says_no_failure_of_the_store() {
        type Why = fn() -> io::Error;
        let cases: [(Why, &str); 2] = [
            (
                || DaemonStops.into(),
                "an import stops with the daemon, and the next start reads on",
            ),
            (
                || io::Error::other("the daemon stops"),
                "the store did not take a part of an import: the daemon stops",
            ),
        ];
        for (why, says) in cases {
            let home = Home::new("import-importer-stops").unwrap();
            let projects = home.folder().join("projects");
            let session = projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl");
            std::fs::create_dir_all(session.parent().unwrap()).unwrap();
            let one = line(&session, "");
            std::fs::write(&session, &one).unwrap();
            assert!(folders::add(home.folder(), "claude-code", &projects).unwrap());
            let start = |keep: &mut dyn Keep| {
                Importer::start(home.folder(), "claude-code", no_resume, keep).unwrap()
            };
            let mut none = TakesNone(why);
            let mut importer = start(&mut none);
            let ticked = importer.tick(&mut none);
            assert_eq!((ticked.parts, ticked.said), (0, vec![says.to_owned()]));
            assert_eq!(
                importer.tick(&mut none).said,
                Vec::<String>::new(),
                "it is said once"
            );
            let mut kept = Lines::default();
            assert_eq!(start(&mut kept).tick(&mut kept).parts, 1);
            assert_eq!(kept.0, [one]);
        }
    }

    /// A keeper that says of each part whether it takes it now, and keeps the lines of those that it took. A part without a
    /// line carries a progress alone.
    struct Asked<'a> {
        says: &'a dyn Fn(&str) -> io::Result<()>,
        asked: usize,
        /// How often it was asked for a progress alone.
        alone: usize,
        lines: String,
        bodies: Vec<Value>,
    }

    impl<'a> Asked<'a> {
        fn new(says: &'a dyn Fn(&str) -> io::Result<()>) -> Self {
            Self {
                says,
                asked: 0,
                alone: 0,
                lines: String::new(),
                bodies: Vec::new(),
            }
        }
    }

    impl Keep for Asked<'_> {
        fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
            Ok(self.bodies.clone())
        }

        fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
            let lines = String::from_utf8(part.bytes.to_vec()).unwrap();
            self.asked += usize::from(!lines.is_empty());
            self.alone += usize::from(lines.is_empty());
            (self.says)(&lines)?;
            let observed = Observed::default();
            let body = progress(&observed);
            body.as_ref().map_or(Ok(()), taken)?;
            self.bodies.extend(body);
            self.lines += &lines;
            Ok(observed)
        }
    }

    /// A home whose importer follows `count` transcripts, and the paths of them in the order of a tick.
    fn followed(name: &str, count: usize) -> (Home, Vec<PathBuf>) {
        let home = Home::new(name).unwrap();
        let project = home.folder().join("projects").join("p-one");
        std::fs::create_dir_all(&project).unwrap();
        assert!(folders::add(home.folder(), "claude-code", project.parent().unwrap()).unwrap());
        let path = |n| project.join(format!("10000000-0000-4000-8000-{n:012}.jsonl"));
        (home, (0..count).map(path).collect())
    }

    /// The key of the transcript at `path`, which is one of a session.
    fn key_of(path: &Path) -> String {
        path.file_stem().unwrap().to_str().unwrap().to_owned()
    }

    /// What the readers hear of the transcript `key` in `home`.
    fn heard(home: &Home, key: &str) -> Finding {
        let places = super::super::find::of(home.folder(), "claude-code");
        places.unwrap().find(key)
    }

    /// Line `n` of the transcript at `path`, so long that no other one goes in a part with it.
    fn alone(path: &Path, n: usize) -> String {
        let pad = " ".repeat(BOUNDS.part / 2);
        String::from_utf8(line(path, &format!(",\"n\":{n},\"pad\":\"{pad}\""))).unwrap()
    }

    /// The keeper takes the first line of a transcript and leaves the second for later. Every other transcript is read
    /// on the same tick. Once the keeper takes it, the transcript goes on from there, in its order and with nothing
    /// twice, also where a daemon started meanwhile and where the file grew.
    #[test]
    fn a_transcript_that_waits_for_the_keeper_holds_up_no_other_and_loses_nothing() {
        let (home, paths) = followed("import-importer-later", 3);
        let lines = |path: &Path, ns: std::ops::Range<usize>| -> String {
            ns.map(|n| alone(path, n)).collect()
        };
        for (path, first) in paths.iter().zip([1, 1, 2]) {
            std::fs::write(path, lines(path, first..4)).unwrap();
        }
        let waits = std::cell::Cell::new(true);
        // The second line of the first file, and the first one of the last file.
        let left = [&paths[0], &paths[2]].map(|path| {
            let whole = alone(path, 2);
            whole.split_once(",\"pad").unwrap().0.to_owned()
        });
        let says = |lines: &str| {
            let is_one = left.iter().any(|left| lines.starts_with(left));
            if waits.get() && is_one {
                return Err(NotNow.into());
            }
            Ok(())
        };
        let mut keep = Asked::new(&says);
        for restarts in 0..3 {
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
            for _ in 0..2 {
                assert_eq!(importer.tick(&mut keep).said, Vec::<String>::new());
            }
            let taken = [lines(&paths[0], 1..2), lines(&paths[1], 1..4)].concat();
            assert_eq!(keep.lines.len(), taken.len(), "{restarts} starts");
            assert!(keep.lines == taken, "{restarts} starts");
            // The session is bound by the first part that was kept of its transcript.
            let of = [0, 1, 2].map(|at| heard(&home, &key_of(&paths[at])));
            assert!(
                matches!(&of, [Finding::At(_), Finding::At(_), Finding::NotLooked]),
                "{restarts} starts: {of:?}"
            );
        }
        append(&paths[0], alone(&paths[0], 4).as_bytes());
        waits.set(false);
        keep.lines.clear();
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        let rest = [lines(&paths[0], 2..5), lines(&paths[2], 2..4)].concat();
        assert!(keep.lines == rest, "what was left goes on in its order");
        let asked = keep.asked;
        importer.tick(&mut keep);
        assert_eq!(keep.asked, asked, "nothing is read twice");
    }

    /// A transcript that the keeper left is there. So who looks for it hears that it was not looked at yet, and not that there
    /// is none: for a session without a file and for a worker of one that has its own, also on a tick that asks for neither.
    #[test]
    fn a_transcript_that_waits_for_the_keeper_is_not_told_as_missing() {
        let (home, paths) = followed("import-importer-told", 2);
        let (session, worker) = (key_of(&paths[0]), "a0000000000000001");
        let subagents = paths[0].with_extension("").join("subagents");
        std::fs::create_dir_all(&subagents).unwrap();
        let of_the_worker = subagents.join(format!("agent-{worker}.jsonl"));
        std::fs::write(&paths[0], line(&paths[0], ",\"n\":1")).unwrap();
        for path in [&paths[1], &of_the_worker] {
            std::fs::write(path, line(path, ",\"n\":2")).unwrap();
        }
        let waits = std::cell::Cell::new(true);
        let says = |lines: &str| {
            if waits.get() && lines.contains("\"n\":2") {
                return Err(NotNow.into());
            }
            Ok(())
        };
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        let left = [format!("{session}.{worker}"), key_of(&paths[1])];
        for tick in 0..3 * HEAD_TICKS {
            let ticked = importer.tick(&mut keep);
            assert_eq!(ticked.said, Vec::<String>::new());
            assert!(ticked.left.iter().eq(&left), "{tick}: {:?}", ticked.left);
            for key in &left {
                assert_eq!(heard(&home, key), Finding::NotLooked, "{tick}: {key}");
            }
            assert!(matches!(heard(&home, &session), Finding::At(_)), "{tick}");
        }
        let places = super::super::find::of(home.folder(), "claude-code").unwrap();
        assert_eq!(places.workers(&session).len(), 1, "the worker is named");
        // One whose file is gone waits for nothing.
        std::fs::remove_file(&paths[1]).unwrap();
        let ticked = importer.tick(&mut keep);
        assert!(ticked.left.iter().eq(&left[..1]), "{:?}", ticked.left);
        std::fs::write(&paths[1], line(&paths[1], ",\"n\":2")).unwrap();
        waits.set(false);
        let mut ticked = Ticked::default();
        for _ in 0..HEAD_TICKS {
            ticked = importer.tick(&mut keep);
        }
        assert!(ticked.left.is_empty(), "{:?}", ticked.left);
        for key in &left {
            assert!(matches!(heard(&home, key), Finding::At(_)), "{key}");
        }
    }

    /// The keeper may leave a part without a line too. The progress that it carries waits then by itself: the tick goes on to
    /// the other transcripts and says nothing, and so does the stop.
    #[test]
    fn a_progress_that_waits_for_the_keeper_holds_up_no_other() {
        let (home, paths) = followed("import-importer-alone", 2);
        for path in &paths {
            std::fs::write(path, [alone(path, 1), alone(path, 2)].concat()).unwrap();
        }
        let waits = std::cell::Cell::new(true);
        let says = |lines: &str| {
            if waits.get() && lines.is_empty() {
                return Err(NotNow.into());
            }
            Ok(())
        };
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        assert_eq!((keep.asked, keep.bodies.len()), (4, 2), "the premise");
        let last = alone(&paths[1], 3);
        append(&paths[1], last.as_bytes());
        let ticked = importer.tick(&mut keep);
        assert_eq!(ticked.said, Vec::<String>::new());
        assert!(
            ticked.left.iter().eq([&key_of(&paths[0])]),
            "{:?}",
            ticked.left
        );
        assert!(keep.lines.ends_with(&last), "the other one is read");
        // After a while each is asked for once in a minute.
        for _ in 0..HEAD_TICKS + 1 {
            importer.tick(&mut keep);
        }
        let before = keep.alone;
        for _ in 0..HEAD_TICKS {
            importer.tick(&mut keep);
        }
        assert_eq!(keep.alone - before, 2);
        assert_eq!(importer.stop(&mut keep).said, Vec::<String>::new());
        assert_eq!(keep.bodies.len(), 2, "each progress waits");
        waits.set(false);
        let mut ticked = Ticked::default();
        for _ in 0..HEAD_TICKS {
            ticked = importer.tick(&mut keep);
        }
        assert!(ticked.left.is_empty(), "{:?}", ticked.left);
        assert_eq!(keep.bodies.len(), 4, "each is kept");
    }

    /// A session has its file, and the keeper leaves the rest of it. After a minute it is asked for once in a minute. Once a part
    /// is kept and the next one is left, that is another wait: each tick asks again.
    #[test]
    fn a_transcript_that_goes_on_waits_anew() {
        let (home, paths) = followed("import-importer-anew", 1);
        let path = &paths[0];
        let whole = [1, 2, 3].map(|n| alone(path, n));
        std::fs::write(path, whole.concat()).unwrap();
        let kept = std::cell::Cell::new(1);
        let says = |lines: &str| {
            if whole[kept.get()..].iter().any(|one| lines == one) {
                return Err(NotNow.into());
            }
            Ok(())
        };
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        let mut asks = |keep: &mut Asked<'_>| {
            let before = keep.asked;
            importer.tick(keep);
            keep.asked - before
        };
        assert_eq!(asks(&mut keep), 2, "the first is kept");
        for _ in 1..HEAD_TICKS {
            assert_eq!(asks(&mut keep), 1);
        }
        let of_a_minute: usize = (0..HEAD_TICKS).map(|_| asks(&mut keep)).sum();
        assert_eq!(of_a_minute, 1);
        kept.set(2);
        let ticks = (0..HEAD_TICKS).find(|_| asks(&mut keep) == 2);
        assert!(ticks.is_some(), "the second is kept");
        for _ in 1..HEAD_TICKS {
            assert_eq!(asks(&mut keep), 1);
        }
    }

    /// Many looks follow a tick at once. Each asks for what the keeper left, and none counts for the minute after which that rests:
    /// each tick of the minute asks for it still, and from then on one in a minute.
    #[test]
    fn a_look_behind_a_tick_brings_no_rest_nearer() {
        let (home, paths) = followed("import-importer-again", 1);
        std::fs::write(&paths[0], line(&paths[0], "")).unwrap();
        let mut keep = Asked::new(&|_| Err(NotNow.into()));
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        for look in 1..=3 * HEAD_TICKS {
            let ticked = importer.look_again(&mut keep);
            assert!(ticked.left.contains(&key_of(&paths[0])), "{ticked:?}");
            assert_eq!(keep.asked as u64, 1 + look);
        }
        let mut asks = || {
            let before = keep.asked;
            importer.tick(&mut keep);
            keep.asked - before
        };
        for tick in 1..HEAD_TICKS {
            assert_eq!(asks(), 1, "tick {tick}");
        }
        let of_a_minute: usize = (0..HEAD_TICKS).map(|_| asks()).sum();
        assert_eq!(of_a_minute, 1, "it rests");
    }

    /// Many looks follow a tick at once while a transcript grows. Its progress comes to the log no sooner by them.
    #[test]
    fn a_look_behind_a_tick_brings_no_progress_nearer() {
        let (home, paths) = followed("import-importer-again-progress", 1);
        let path = &paths[0];
        let grows = |n: u64| append(path, &line(path, &format!(",\"n\":{n}")));
        std::fs::write(path, line(path, "")).unwrap();
        let mut keep = Asked::new(&|_| Ok(()));
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        grows(0);
        importer.tick(&mut keep);
        importer.tick(&mut keep);
        assert_eq!(keep.bodies.len(), 2, "it was read to its end once");
        for n in 1..=2 * PROGRESS_TICKS {
            grows(n);
            assert_eq!(importer.look_again(&mut keep).parts, 1);
        }
        assert_eq!(keep.bodies.len(), 2);
        let ticks = (1..=2 * PROGRESS_TICKS).find(|_| {
            importer.tick(&mut keep);
            keep.bodies.len() == 3
        });
        assert_eq!(ticks, Some(PROGRESS_TICKS));
    }

    /// A file that was written again in place with the same length is known by its head alone. Once the keeper left it, each
    /// tick finds it so and asks for it, as for any other.
    #[test]
    fn a_file_written_again_in_place_waits_for_the_keeper_as_any_other() {
        let (home, paths) = followed("import-importer-in-place", 1);
        let path = &paths[0];
        std::fs::write(path, line(path, ",\"n\":1")).unwrap();
        let says = |lines: &str| {
            if lines.contains("\"n\":2") {
                return Err(NotNow.into());
            }
            Ok(())
        };
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        std::fs::write(path, line(path, ",\"n\":2")).unwrap();
        for _ in 0..HEAD_TICKS {
            if keep.asked == 1 {
                importer.tick(&mut keep);
            }
        }
        assert_eq!(keep.asked, 2, "the premise: its head was read");
        for asked in 3..6 {
            assert_eq!(importer.tick(&mut keep).left.len(), 1);
            assert_eq!(keep.asked, asked);
        }
    }

    /// A session has two files, and the keeper leaves the one that was chosen. That the other is passed over is said once, also
    /// after a minute, from which on nothing is chosen on most ticks.
    #[test]
    fn a_second_file_of_a_session_that_waits_is_said_once() {
        let (home, paths) = followed("import-importer-second", 1);
        let copy = home.folder().join("projects").join("p-two");
        std::fs::create_dir_all(&copy).unwrap();
        let copy = copy.join(paths[0].file_name().unwrap());
        for path in [&paths[0], &copy] {
            std::fs::write(path, line(path, "")).unwrap();
        }
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        let ticks = 4 * HEAD_TICKS;
        let said: Vec<String> = (0..ticks)
            .flat_map(|_| importer.tick(&mut keep).said)
            .collect();
        assert_eq!(said, [twice(&copy, &paths[0])]);
        assert!(keep.asked < usize::try_from(ticks).unwrap(), "the premise");
        std::fs::remove_file(&copy).unwrap();
        importer.tick(&mut keep);
        assert!(importer.twice.is_empty(), "one that went is forgotten");
    }

    /// The keeper left a transcript, and then its file is one that holds nothing for the session: it was emptied, or written
    /// again with the lines of another session, or a judgement refuses it. Then nothing is left of it, whether the session
    /// has a file or not. So it is for one without a file where no line names a session.
    #[test]
    fn a_transcript_whose_file_holds_nothing_for_it_any_more_is_not_left() {
        for (case, is_bound) in [0, 1, 2, 3, 0, 1, 3]
            .into_iter()
            .zip([false; 4].into_iter().chain([true; 3]))
        {
            let mut world = World::new("import-importer-nothing", &[]);
            let path = &many(&world.projects, 0..1, &[1])[0];
            let key = key_of(path);
            if is_bound {
                world.tick();
                append(path, &n(path, 2));
            }
            // A progress alone is taken.
            let says = |lines: &str| {
                if lines.is_empty() {
                    return Ok(());
                }
                Err(NotNow.into())
            };
            let mut keep = Asked::new(&says);
            let left = world.importer.tick_by(&mut keep, &world.grants).left;
            assert!(left.contains(&key), "the premise");
            match case {
                0 => std::fs::write(path, "").unwrap(),
                1 => std::fs::write(path, n(&path.with_file_name(OTHER), 1)).unwrap(),
                2 => std::fs::write(path, "{\"type\":\"mode\"}\n").unwrap(),
                _ => world.grants.grant(path),
            }
            let left = world.importer.tick_by(&mut keep, &world.grants).left;
            assert!(left.is_empty(), "{case}, {is_bound}: {left:?}");
            if is_bound {
                continue;
            }
            let found = heard(&world.home, &key);
            let expected = if case < 3 {
                Finding::NoneListed
            } else {
                Finding::Refused
            };
            assert_eq!(found, expected, "{case}");
        }
    }

    /// Of a transcript that the keeper left and that another program holds then, what was left still waits.
    #[cfg(windows)]
    #[test]
    fn a_transcript_that_another_program_holds_is_left_still() {
        let (home, paths) = followed("import-importer-left-held", 1);
        std::fs::write(&paths[0], line(&paths[0], "")).unwrap();
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        for locked in [false, true] {
            let _held = held_by_another(&paths[0], locked);
            let asked = keep.asked;
            assert_eq!(importer.tick(&mut keep).left.len(), 1, "{locked}");
            assert_eq!(keep.asked, asked, "the premise");
        }
    }

    /// Each tick names what is left, also one that ends before it comes there: for want of open files, at a list of folders that
    /// does not read, or at a store that is busy, at the transcript itself or at one before it.
    #[test]
    fn a_tick_that_ends_early_names_what_is_left() {
        let (home, paths) = followed("import-importer-ends", 2);
        for path in &paths {
            std::fs::write(path, line(path, "")).unwrap();
        }
        let busy = std::cell::Cell::new(None::<usize>);
        let says = |lines: &str| match busy.get() {
            Some(at) if lines.contains(&key_of(&paths[at])) => Err(io::Error::other("busy")),
            _ => Err(NotNow.into()),
        };
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        let left = importer.tick(&mut keep).left;
        assert_eq!(left.len(), 2, "the premise");
        for at in 0..2 {
            busy.set(Some(at));
            assert_eq!(importer.tick(&mut keep).left, left, "busy at {at}");
        }
        busy.set(None);
        let asked = keep.asked;
        let (ticked, _) = within(0, || importer.tick(&mut keep));
        assert!(early(&ticked.said), "the premise: {:?}", ticked.said);
        assert_eq!(ticked.left, left);
        let list = folders::list_file(home.folder(), "claude-code");
        std::fs::write(list, [0xff]).unwrap();
        let ticked = importer.tick(&mut keep);
        assert!(
            ticked.said[0].contains("does not read"),
            "{:?}",
            ticked.said
        );
        assert_eq!(ticked.left, left);
        assert_eq!(keep.asked, asked, "none of the two asked");
    }

    /// The keeper leaves what was not read of a marked transcript. Its mark stays, and so does what the importer knows of it: once
    /// the keeper takes it, it is said how much was passed over, and a later line is read.
    #[test]
    fn a_marked_transcript_that_waits_for_the_keeper_stays_as_it_is() {
        let mut world = World::new("import-importer-marked", &[]);
        let path = &many(&world.projects, 0..1, &[1])[0];
        let key = key_of(path);
        world.tick();
        let before = world.importer.progressed().0[&key].clone();
        world.grants.grant(path);
        append(path, &lines_of(path, &[2, 3]));
        world.tick();
        world.grants.take(path);
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        for tick in 0..2 * HEAD_TICKS {
            let ticked = world.importer.tick_by(&mut keep, &world.grants);
            assert_eq!(ticked.said, Vec::<String>::new(), "{tick}");
            assert!(ticked.left.contains(&key), "{tick}");
            assert_eq!(world.importer.progressed().0[&key], before, "{tick}");
            assert_eq!(heard(&world.home, &key), Finding::Refused, "{tick}");
        }
        assert_eq!(
            (keep.asked, keep.lines.len()),
            (0, 0),
            "no line is asked for"
        );
        let said: Vec<String> = (0..HEAD_TICKS).flat_map(|_| world.tick().2).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("2 lines, is passed over"), "{said:?}");
        append(path, &n(path, 4));
        world.tick();
        assert_eq!(world.lines(), lines_of(path, &[1, 4]));
    }

    /// What stands behind each test of what is left.
    const LEFT: &str = "the doc of Ticked::left";

    /// Another program puts a file of its own at a path of the walk, between the walk and the reads.
    struct Meanwhile<'a> {
        looks: folders::Looks,
        then: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
    }

    impl Judge for Meanwhile<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            self.looks.judge(handle, path, what)
        }

        fn walked(&self) {
            if let Some(then) = self.then.take() {
                then();
            }
        }
    }

    /// The tick of the importer in which that program puts the file at the path of `from` to `to`.
    fn replaced_in(importer: &mut Importer, keep: &mut dyn Keep, from: &Path, to: &Path) -> Ticked {
        let judge = Meanwhile {
            looks: folders::Looks::default(),
            then: RefCell::new(Some(Box::new(|| std::fs::rename(from, to).unwrap()))),
        };
        importer.tick_by(keep, &judge)
    }

    /// A session has its file, and the rest of it is left. Then no tick comes to read it: the process has no open file for it,
    /// the file is replaced by another between the walk and the read, or another program holds it. It is named on each of these
    /// ticks and on each after them, also where the file was written again in place, which its length does not tell.
    #[test]
    fn a_session_with_its_file_is_named_while_no_look_at_it_comes_about() {
        for in_place in [false, true] {
            let (home, paths) = followed("import-importer-bound", 1);
            let path = &paths[0];
            std::fs::write(path, line(path, ",\"n\":1")).unwrap();
            let says = |lines: &str| {
                if lines.contains("\"n\":2") {
                    return Err(NotNow.into());
                }
                Ok(())
            };
            let mut keep = Asked::new(&says);
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
            importer.tick(&mut keep);
            assert!(matches!(heard(&home, &key_of(path)), Finding::At(_)));
            let rest = line(path, ",\"n\":2");
            if in_place {
                std::fs::write(path, &rest).unwrap();
            } else {
                append(path, &rest);
            }
            let is_left = (0..=HEAD_TICKS).any(|_| !importer.tick(&mut keep).left.is_empty());
            assert!(is_left, "the premise");
            let mut short = 0;
            for opens in 0..12 {
                let ticked = open::after(opens, || importer.tick(&mut keep));
                short += usize::from(early(&ticked.said));
                assert_eq!(ticked.left.len(), 1, "{in_place}, {opens} opens: {LEFT}");
                assert_eq!(importer.tick(&mut keep).left.len(), 1, "{in_place}: {LEFT}");
            }
            assert!(short > 5, "the premise: {short}");
            #[cfg(windows)]
            for locked in [false, true] {
                let held = held_by_another(path, locked);
                for tick in 0..HEAD_TICKS + 2 {
                    let left = importer.tick(&mut keep).left.len();
                    assert_eq!(left, 1, "{in_place}, {locked}, {tick}: {LEFT}");
                }
                drop(held);
                assert_eq!(importer.tick(&mut keep).left.len(), 1, "{in_place}: {LEFT}");
            }
            let other = home.folder().join("other.jsonl");
            for _ in 0..=HEAD_TICKS {
                std::fs::write(&other, &rest).unwrap();
                let left = replaced_in(&mut importer, &mut keep, &other, path).left;
                assert_eq!(left.len(), 1, "{in_place}: {LEFT}");
            }
        }
    }

    /// The same for a session without a file, of which the keeper left the first lines.
    #[test]
    fn a_session_without_a_file_is_named_where_its_file_is_replaced_in_a_tick() {
        let (home, paths) = followed("import-importer-replaced", 1);
        std::fs::write(&paths[0], line(&paths[0], "")).unwrap();
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        let other = home.folder().join("other.jsonl");
        for _ in 0..=HEAD_TICKS {
            std::fs::write(&other, line(&paths[0], "")).unwrap();
            let left = replaced_in(&mut importer, &mut keep, &other, &paths[0]).left;
            assert_eq!(left.len(), 1, "{LEFT}");
        }
        // It goes in the tick. The next walk comes to its place and finds none.
        for left in [1, 0] {
            let judge = Meanwhile {
                looks: folders::Looks::default(),
                then: RefCell::new(Some(Box::new(|| drop(std::fs::remove_file(&paths[0]))))),
            };
            assert_eq!(
                importer.tick_by(&mut keep, &judge).left.len(),
                left,
                "{LEFT}"
            );
        }
    }

    /// The folder of a transcript that is left cannot be walked: it is away with the listed folder, or another program holds
    /// it. The transcript is named until a walk comes to its place again. Where its folder is gone then, or the listed one is
    /// off the list, nothing of it is left.
    #[test]
    fn a_transcript_under_a_folder_that_is_not_walked_is_named() {
        for is_bound in [false, true] {
            for goes in [false, true] {
                let (home, paths) = followed("import-importer-unwalked", 1);
                let path = &paths[0];
                let project = path.parent().unwrap();
                let projects = project.parent().unwrap();
                std::fs::write(path, line(path, ",\"n\":1")).unwrap();
                let says = |lines: &str| {
                    if !is_bound || lines.contains("\"n\":2") {
                        return Err(NotNow.into());
                    }
                    Ok(())
                };
                let mut keep = Asked::new(&says);
                let mut importer =
                    Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
                importer.tick(&mut keep);
                append(path, &line(path, ",\"n\":2"));
                assert_eq!(importer.tick(&mut keep).left.len(), 1, "the premise");
                let aside = home.folder().join("aside");
                std::fs::rename(projects, &aside).unwrap();
                for _ in 0..3 {
                    assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                }
                std::fs::rename(&aside, projects).unwrap();
                #[cfg(windows)]
                {
                    let held = shut(project);
                    for _ in 0..3 {
                        assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                    }
                    drop(held);
                }
                assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                // It has another name, and is held before any look saw it there.
                #[cfg(windows)]
                {
                    let renamed = project.with_file_name("p-renamed");
                    std::fs::rename(project, &renamed).unwrap();
                    let held = shut(&renamed);
                    for _ in 0..3 {
                        assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                    }
                    drop(held);
                    std::fs::rename(&renamed, project).unwrap();
                    assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                }
                // Another folder stands at its path, and is held before any look saw it.
                let before = home.folder().join("before");
                std::fs::rename(project, &before).unwrap();
                std::fs::create_dir(project).unwrap();
                std::fs::copy(before.join(path.file_name().unwrap()), path).unwrap();
                #[cfg(windows)]
                {
                    let held = shut(project);
                    for _ in 0..3 {
                        assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                    }
                    drop(held);
                }
                assert_eq!(importer.tick(&mut keep).left.len(), 1, "{is_bound}: {LEFT}");
                if goes {
                    std::fs::remove_dir_all(project).unwrap();
                } else {
                    let list = folders::list_file(home.folder(), "claude-code");
                    std::fs::remove_file(list).unwrap();
                }
                let left = importer.tick(&mut keep).left;
                assert!(left.is_empty(), "{is_bound}, {goes}: {LEFT}");
            }
        }
    }

    /// A transcript is left, and its file is moved below another listed folder, which goes away then. The transcript is named by
    /// where its file was seen last, also where a file of its name in the folder that it left holds the lines of another session.
    #[test]
    fn a_transcript_that_moved_to_a_folder_that_is_away_is_named() {
        let (home, paths) = followed("import-importer-moved-away", 1);
        let (path, drive) = (&paths[0], home.folder().join("drive"));
        std::fs::create_dir_all(drive.join("p-two")).unwrap();
        assert!(folders::add(home.folder(), "claude-code", &drive).unwrap());
        std::fs::write(path, line(path, ",\"n\":1")).unwrap();
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        // It rests, and the next tick is none of its own.
        while importer.ticks <= HEAD_TICKS
            || (importer.ticks + 1 + spread(&key_of(path))).is_multiple_of(HEAD_TICKS)
        {
            assert_eq!(importer.tick(&mut keep).left.len(), 1, "the premise");
        }
        let moved = drive.join("p-two").join(path.file_name().unwrap());
        std::fs::rename(path, &moved).unwrap();
        assert_eq!(importer.tick(&mut keep).left.len(), 1, "{LEFT}");
        std::fs::rename(&drive, home.folder().join("aside")).unwrap();
        for tick in 0..=2 * HEAD_TICKS {
            assert_eq!(importer.tick(&mut keep).left.len(), 1, "{tick}: {LEFT}");
            if tick == 1 {
                std::fs::write(path, line(&path.with_file_name(OTHER), ",\"n\":1")).unwrap();
            }
        }
    }

    /// A transcript rests, and its file is moved to another folder, which a judgement refuses then, or the one over it. Nothing is
    /// left of it, as no tick reads those lines. A file of its name in the folder that it left, with the lines of another session,
    /// changes nothing in that. The refusal marked the folder, so once it passes the keeper is asked for a progress alone, which
    /// says that those lines are passed over, and the transcript is named until that is taken.
    #[test]
    fn nothing_is_left_of_a_transcript_under_a_refused_folder() {
        for is_over in [false, true] {
            let mut world = World::new("import-importer-refused-folder", &[]);
            let path = &many(&world.projects, 0..1, &[1])[0];
            let key = key_of(path);
            let is_taken = Cell::new(false);
            let says = |_: &str| {
                if is_taken.get() {
                    return Ok(());
                }
                Err(NotNow.into())
            };
            let mut keep = Asked::new(&says);
            for _ in 0..HEAD_TICKS {
                world.importer.tick_by(&mut keep, &world.grants);
            }
            let asked = keep.asked;
            while keep.asked == asked {
                world.importer.tick_by(&mut keep, &world.grants);
            }
            let asked = keep.asked;
            let folder = world.projects.join("p-other");
            let below = folder.join("below");
            std::fs::create_dir_all(&below).unwrap();
            let moved = below.join(path.file_name().unwrap());
            std::fs::rename(path, &moved).unwrap();
            let left = world.importer.tick_by(&mut keep, &world.grants).left;
            assert_eq!((left.len(), keep.asked), (1, asked), "the premise");
            let refused = if is_over { &folder } else { &below };
            world.grants.grant(refused);
            std::fs::write(path, n(&path.with_file_name(OTHER), 1)).unwrap();
            for tick in 0..HEAD_TICKS {
                let left = world.importer.tick_by(&mut keep, &world.grants).left;
                assert!(!left.contains(&key), "{is_over}, {tick}: {LEFT}");
            }
            world.grants.take(refused);
            let (asked, alone) = (keep.asked, keep.alone);
            let left = world.importer.tick_by(&mut keep, &world.grants).left;
            assert!(left.contains(&key), "{is_over}: {LEFT}");
            assert_eq!((keep.asked - asked, keep.alone - alone), (0, 1));
            is_taken.set(true);
            let ticked = world.importer.tick_by(&mut keep, &world.grants);
            assert!(!ticked.left.contains(&key), "{is_over}: {LEFT}");
            assert_eq!((read_on(&ticked.said), &*keep.lines), (1, ""));
        }
    }

    /// A listed folder lies in another one, and is away or held while that one, or a folder between them, is refused. What is
    /// left under it is named, also where the walk of the other one saw it last, since it is read once its own folder is back.
    /// With that one off the list nothing of it is left, nor once the other one passes, as its walk finds nothing there.
    #[test]
    fn a_transcript_whose_own_listed_folder_is_away_in_a_refused_one_is_named() {
        for (is_new, passes) in [(false, false), (false, true), (true, false), (true, true)] {
            for is_between in [false, true] {
                let mut world = World::new("import-importer-nested", &[]);
                let home = world.home.folder().to_owned();
                let between = world.projects.join("between");
                let own = between.join("drive");
                let path = &many(&own, 0..1, &[1])[0];
                let lists = || assert!(folders::add(&home, "claude-code", &own).unwrap());
                if !is_new {
                    lists();
                }
                let refused = if is_between {
                    between.clone()
                } else {
                    world.projects.clone()
                };
                let says = |_: &str| Err(NotNow.into());
                let mut keep = Asked::new(&says);
                let mut tick = || {
                    let left = world.importer.tick_by(&mut keep, &world.grants).left;
                    (left.contains(&key_of(path)), keep.asked)
                };
                assert_eq!(tick(), (true, 1), "the premise");
                if is_new {
                    lists();
                }
                world.grants.grant(&refused);
                #[cfg(windows)]
                {
                    let held = shut(&own);
                    for _ in 0..3 {
                        assert_eq!(tick(), (true, 1), "{is_new}, {is_between}: {LEFT}");
                    }
                    drop(held);
                }
                let aside = home.join("aside");
                std::fs::rename(&own, &aside).unwrap();
                for _ in 0..3 {
                    assert_eq!(tick(), (true, 1), "{is_new}, {is_between}: {LEFT}");
                }
                std::fs::rename(&aside, &own).unwrap();
                assert_eq!(tick(), (true, 2), "its lines are read");
                std::fs::rename(&own, &aside).unwrap();
                if passes {
                    world.grants.take(&refused);
                } else {
                    assert!(folders::remove(&home, "claude-code", &own).unwrap());
                }
                assert!(!tick().0, "{is_new}, {is_between}, {passes}: {LEFT}");
            }
        }
    }

    /// Another folder stands at the place of one over a transcript that is left, as where a copy was put back, and a judgement
    /// refuses it before any look saw it pass. It is the listed one, or one below it. That one more listed folder is away says
    /// nothing of it.
    #[test]
    fn a_refused_folder_counts_at_its_path_too() {
        for is_listed in [false, true] {
            let mut world = World::new("import-importer-refused-anew", &[]);
            let away = world.projects.with_file_name("away");
            std::fs::create_dir(&away).unwrap();
            assert!(folders::add(world.home.folder(), "claude-code", &away).unwrap());
            std::fs::remove_dir(&away).unwrap();
            let path = &many(&world.projects, 0..1, &[1])[0];
            let project = path.parent().unwrap();
            let says = |_: &str| Err(NotNow.into());
            let mut keep = Asked::new(&says);
            let left = world.importer.tick_by(&mut keep, &world.grants).left;
            assert_eq!(left.len(), 1, "the premise");
            let refused = if is_listed { &*world.projects } else { project };
            let text = std::fs::read(path).unwrap();
            let aside = world.projects.with_file_name("aside");
            std::fs::rename(refused, &aside).unwrap();
            std::fs::create_dir_all(project).unwrap();
            std::fs::write(path, text).unwrap();
            world.grants.grant(refused);
            for _ in 0..3 {
                let left = world.importer.tick_by(&mut keep, &world.grants).left;
                assert!(left.is_empty(), "{is_listed}: {LEFT}");
            }
        }
    }

    /// The listed folder lets its names be read and nothing in it be opened, so nobody knows which folder is refused there. Nothing
    /// is left of what lies under it, nor of a transcript that does not open so by itself. Neither is marked, so the keeper is
    /// asked for its lines again once the folder opens.
    #[cfg(unix)]
    #[test]
    fn a_transcript_under_a_folder_that_opens_nothing_is_named_once_it_does() {
        use std::os::unix::fs::PermissionsExt as _;

        let (home, paths) = followed("import-importer-opens-nothing", 1);
        let project = paths[0].parent().unwrap();
        std::fs::write(&paths[0], line(&paths[0], "")).unwrap();
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        assert_eq!(importer.tick(&mut keep).left.len(), 1, "the premise");
        for folder in [project.parent().unwrap(), project] {
            let mode =
                |mode| std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode));
            mode(0o600).unwrap();
            let is_let_past = std::fs::File::open(&paths[0]).is_ok();
            let named = importer.tick(&mut keep).left.len();
            mode(0o700).unwrap();
            if is_let_past {
                eprintln!("the system lets this process search past the mode");
                return;
            }
            assert_eq!(named, 0, "{LEFT}");
            assert_eq!(importer.tick(&mut keep).left.len(), 1, "{LEFT}");
        }
    }

    /// Two files whose rests are left stand under each other's names. Nothing is read of either then, so neither is named. Once
    /// the names are put right, each is asked for again.
    #[test]
    fn two_files_under_each_others_names_are_not_left() {
        let (home, paths) = followed("import-importer-left-swapped", 2);
        for path in &paths {
            std::fs::write(path, line(path, ",\"n\":1")).unwrap();
        }
        let says = |lines: &str| {
            if lines.contains("\"n\":2") {
                return Err(NotNow.into());
            }
            Ok(())
        };
        let mut keep = Asked::new(&says);
        let mut importer =
            Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
        importer.tick(&mut keep);
        for path in &paths {
            append(path, &line(path, ",\"n\":2"));
        }
        assert_eq!(importer.tick(&mut keep).left.len(), 2, "the premise");
        let aside = home.folder().join("aside.jsonl");
        for left in [0, 2] {
            swap(&paths, &aside);
            assert_eq!(importer.tick(&mut keep).left.len(), left, "{LEFT}");
        }
    }

    /// Puts each of the first two files at the path of the other.
    fn swap(paths: &[PathBuf], aside: &Path) {
        std::fs::rename(&paths[0], aside).unwrap();
        std::fs::rename(&paths[1], &paths[0]).unwrap();
        std::fs::rename(aside, &paths[1]).unwrap();
    }

    /// The second file of a session that waits is passed over, which is said once. A tick on which nothing is chosen, for want
    /// of open files or since another program holds the first file, has it said no second time.
    #[test]
    fn a_second_file_is_said_once_over_ticks_that_choose_none() {
        for opens in 4..16 {
            let (home, paths) = followed("import-importer-second-short", 1);
            let copy = home.folder().join("projects").join("p-two");
            std::fs::create_dir_all(&copy).unwrap();
            let copy = copy.join(paths[0].file_name().unwrap());
            for path in [&paths[0], &copy] {
                std::fs::write(path, line(path, "")).unwrap();
            }
            let says = |_: &str| Err(NotNow.into());
            let mut keep = Asked::new(&says);
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
            let mut said = importer.tick(&mut keep).said;
            said.extend(open::after(opens, || importer.tick(&mut keep)).said);
            said.extend(importer.tick(&mut keep).said);
            #[cfg(windows)]
            {
                let held = held_by_another(&paths[0], false);
                said.extend(importer.tick(&mut keep).said);
                drop(held);
                said.extend(importer.tick(&mut keep).said);
            }
            said.retain(|line| line.contains("passed over"));
            assert_eq!(said, [twice(&copy, &paths[0])], "{opens} opens");
        }
    }

    /// The keeper left the progress of a marked transcript, which then ends in half a line, so that nothing of it is passed over
    /// yet. Its progress waits still.
    #[test]
    fn a_marked_transcript_that_ends_in_half_a_line_is_left_still() {
        let mut world = World::new("import-importer-half", &[]);
        let path = &many(&world.projects, 0..1, &[1])[0];
        world.tick();
        world.grants.grant(path);
        append(path, &n(path, 2));
        world.tick();
        world.grants.take(path);
        let says = |_: &str| Err(NotNow.into());
        let mut keep = Asked::new(&says);
        let left = world.importer.tick_by(&mut keep, &world.grants).left;
        assert_eq!(left.len(), 1, "the premise");
        append(path, b"{\"half\":");
        let left = world.importer.tick_by(&mut keep, &world.grants).left;
        assert_eq!(left.len(), 1, "{LEFT}");
    }

    /// A transcript of the drawn orders: its path, the numbers of the lines that its file holds for the session of its name, and
    /// whether the file is there and may be written.
    struct Drawn {
        path: PathBuf,
        holds: Vec<usize>,
        is_there: bool,
        is_of_another: bool,
        #[cfg(windows)]
        held: Option<std::fs::File>,
    }

    impl Drawn {
        fn is_plain(&self) -> bool {
            #[cfg(windows)]
            if self.held.is_some() {
                return false;
            }
            self.is_there && !self.is_of_another
        }
    }

    /// How a step of the drawn orders has the importer tick.
    type Ticks = Box<dyn FnOnce(&mut Importer, &mut Asked<'_>) -> Ticked>;

    /// In every drawn order of what can happen to a transcript and to a tick, one that was named stays so until lines of it were
    /// taken, or until its file held nothing more for its session. Whatever the keeper left is named on that tick. After a minute
    /// in which nothing happens, those are named whose lines wait, and no others. No line is lost or taken twice.
    #[test]
    fn in_every_drawn_order_what_is_left_is_named_until_it_is_taken_or_gone() {
        const FILES: usize = 4;
        const STEPS: usize = 40;
        // The number of the first line. Each is as long as any other.
        const FIRST: usize = 10_000;
        let (mut stayed, mut went) = (0, 0);
        for seed in 1..=80_u64 {
            let mut drawn = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut draw = |below: usize| {
                drawn ^= drawn << 13;
                drawn ^= drawn >> 7;
                drawn ^= drawn << 17;
                usize::try_from(drawn >> 33).unwrap() % below
            };
            let (home, paths) = followed("import-importer-orders", FILES);
            let projects = home.folder().join("projects");
            let (aside, other) = (home.folder().join("aside"), home.folder().join("other"));
            let keys: Vec<String> = paths.iter().map(|path| key_of(path)).collect();
            let text = |path: &Path, n: usize| line(path, &format!(",\"n\":{n}"));
            let mut files: Vec<Drawn> = (paths.iter().enumerate())
                .map(|(at, path)| {
                    std::fs::write(path, text(path, FIRST + at)).unwrap();
                    Drawn {
                        path: path.clone(),
                        holds: vec![FIRST + at],
                        is_there: true,
                        is_of_another: false,
                        #[cfg(windows)]
                        held: None,
                    }
                })
                .collect();
            let mut next = FIRST + FILES;
            let mut is_swapped = false;
            // What the keeper does with each: it leaves the first two at first, so that two have a file and two have none.
            let waits: Vec<Cell<bool>> = (0..FILES).map(|at| Cell::new(at < 2)).collect();
            let busy = Cell::new(None::<usize>);
            let (left, taken) = (RefCell::new(BTreeSet::new()), RefCell::new(BTreeSet::new()));
            let says = |lines: &str| {
                if lines.is_empty() {
                    return Ok(());
                }
                let at = keys.iter().position(|key| lines.contains(key.as_str()));
                let at = at.expect("a line of another session");
                if busy.get() == Some(at) {
                    return Err(io::Error::other("busy"));
                }
                if waits[at].get() {
                    left.borrow_mut().insert(at);
                    return Err(NotNow.into());
                }
                for line in lines.lines() {
                    let n: usize = line.split("\"n\":").nth(1).unwrap()[..5].parse().unwrap();
                    assert!(taken.borrow_mut().insert(n), "{seed}: {n} is taken twice");
                }
                Ok(())
            };
            let mut keep = Asked::new(&says);
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
            let mut named: BTreeSet<String> = BTreeSet::new();
            for step in 0..STEPS {
                let at = draw(FILES);
                // Its names are those of each other now, so nothing happens to either but that they are put right.
                let is_free = files[at].is_plain() && !(is_swapped && at < 2);
                let mut what = "a tick";
                let mut ticks: Ticks = Box::new(|importer, keep| importer.tick(keep));
                let anew = |file: &mut Drawn, next: &mut usize| {
                    file.holds = vec![*next];
                    (file.is_there, file.is_of_another) = (true, false);
                    *next += 1;
                    text(&file.path, *next - 1)
                };
                match draw(14) {
                    0..3 if is_free => {
                        what = "a line";
                        append(&files[at].path, &text(&files[at].path, next));
                        files[at].holds.push(next);
                        next += 1;
                    }
                    3 | 4 => {
                        what = "the keeper turns";
                        waits[at].set(!waits[at].get());
                    }
                    5 if is_free => {
                        what = "written again in place";
                        let lines = anew(&mut files[at], &mut next);
                        std::fs::write(&files[at].path, lines).unwrap();
                    }
                    6 if is_free => {
                        what = "emptied, or of another session";
                        files[at].holds.clear();
                        files[at].is_of_another = draw(2) == 0;
                        let lines = if files[at].is_of_another {
                            text(&files[at].path.with_file_name(OTHER), 0)
                        } else {
                            Vec::new()
                        };
                        std::fs::write(&files[at].path, lines).unwrap();
                    }
                    7 if is_free => {
                        what = "gone";
                        files[at].holds.clear();
                        files[at].is_there = false;
                        std::fs::remove_file(&files[at].path).unwrap();
                    }
                    8 | 9 if is_free || !files[at].is_there || files[at].is_of_another => {
                        what = "another file, in the tick";
                        let lines = anew(&mut files[at], &mut next);
                        std::fs::write(&other, lines).unwrap();
                        let (from, to) = (other.clone(), files[at].path.clone());
                        ticks =
                            Box::new(move |importer, keep| replaced_in(importer, keep, &from, &to));
                    }
                    10 => {
                        what = "a want of open files";
                        let opens = u64::try_from(draw(14)).unwrap();
                        ticks = Box::new(move |importer, keep| {
                            open::after(opens, || importer.tick(keep))
                        });
                    }
                    11 => {
                        what = "a busy store";
                        busy.set(Some(at));
                    }
                    12 if is_swapped || files[..2].iter().all(Drawn::is_plain) => {
                        what = "two names change";
                        swap(&paths, &aside);
                        is_swapped = !is_swapped;
                    }
                    #[cfg(windows)]
                    13 if draw(2) == 0 => {
                        what = "held, or let go";
                        let is_held = files[at].held.is_some();
                        files[at].held = (!is_held && is_free)
                            .then(|| held_by_another(&files[at].path, draw(2) == 0));
                    }
                    13 if files.iter().all(|file| file.is_plain() || !file.is_there) => {
                        what = "the folder is away";
                        std::fs::rename(&projects, &aside).unwrap();
                        let (from, to) = (aside.clone(), projects.clone());
                        ticks = Box::new(move |importer, keep| {
                            let ticked = importer.tick(keep);
                            std::fs::rename(&from, &to).unwrap();
                            ticked
                        });
                    }
                    _ => {}
                }
                left.borrow_mut().clear();
                let before = taken.borrow().clone();
                let ticked = ticks(&mut importer, &mut keep);
                busy.set(None);
                for at in 0..FILES {
                    let is_read = files[at].is_there && !(is_swapped && at < 2);
                    let taken = taken.borrow();
                    let waits = is_read && files[at].holds.iter().any(|n| !taken.contains(n));
                    let was_taken =
                        (files[at].holds.iter()).any(|n| taken.contains(n) && !before.contains(n));
                    let is_named = ticked.left.contains(&keys[at]);
                    let says = || format!("{seed}, step {step}, {what}, {at}: {LEFT}");
                    assert!(is_named || !left.borrow().contains(&at), "{}", says());
                    if named.contains(&keys[at]) {
                        assert!(is_named || was_taken || !waits, "{}", says());
                        let is_unasked = is_named && !left.borrow().contains(&at);
                        stayed += usize::from(is_unasked && !importer.rests(&keys[at]));
                        went += usize::from(!is_named);
                    }
                }
                named = ticked.left;
            }
            #[cfg(windows)]
            for file in &mut files {
                file.held = None;
            }
            let of_a_minute = |importer: &mut Importer, keep: &mut Asked<'_>| {
                (0..=HEAD_TICKS).fold(BTreeSet::new(), |_, _| importer.tick(keep).left)
            };
            let waiting = || -> BTreeSet<String> {
                let taken = taken.borrow();
                (files.iter().enumerate())
                    .filter(|(at, file)| {
                        file.is_there
                            && !(is_swapped && *at < 2)
                            && file.holds.iter().any(|n| !taken.contains(n))
                    })
                    .map(|(at, _)| keys[at].clone())
                    .collect()
            };
            let named = of_a_minute(&mut importer, &mut keep);
            assert_eq!(named, waiting(), "{seed}: {LEFT}");
            waits.iter().for_each(|waits| waits.set(false));
            let named = of_a_minute(&mut importer, &mut keep);
            assert_eq!((named, waiting()), Default::default(), "{seed}: {LEFT}");
        }
        assert!(stayed > 100 && went > 100, "the premise: {stayed}, {went}");
    }

    /// The keeper leaves the progress by which a transcript goes back to where an older build passed over its rest. It is asked
    /// for as any other that is left, and nothing of the transcript is read before, so that its mark stays with the doubt. Once
    /// the keeper takes it, every line of it is read once.
    #[cfg(unix)]
    #[test]
    fn a_doubted_transcript_that_waits_for_the_keeper_loses_nothing() {
        struct LeavesEach(Vec<Value>);
        impl Keep for LeavesEach {
            fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
                Ok(Vec::new())
            }

            fn take(&mut self, _: Part<'_>, progress: Progressing) -> io::Result<Observed> {
                self.0.extend(progress(&Observed::default()));
                Err(NotNow.into())
            }
        }
        let (mut world, paths, _) = left_at_the_limit("import-older-left");
        let path = &paths[2];
        let key = key_of(path);
        world.importer.memory.marked.insert(identity(path));
        let mut keep = LeavesEach(Vec::new());
        let mut asks = |world: &mut World| {
            keep.0.clear();
            let ticked = world.importer.tick_by(&mut keep, &world.grants);
            assert!(ticked.left.contains(&key), "{:?}", ticked.left);
            let memory = &world.importer.memory;
            assert!(memory.doubted.contains(&identity(path)));
            assert!(memory.marked.contains(&identity(path)));
            keep.0
                .iter()
                .filter(|body| body["transcript"] == key.as_str())
                .count()
        };
        for tick in 0..HEAD_TICKS {
            assert_eq!(asks(&mut world), 1, "{tick}");
        }
        let of_a_minute: usize = (0..HEAD_TICKS).map(|_| asks(&mut world)).sum();
        assert_eq!(of_a_minute, 1);
        for _ in 0..HEAD_TICKS {
            world.tick();
        }
        append(path, &n(path, 4));
        world.tick();
        let taken = taken_and_held(&world, &[], &[]).0;
        let of = [1, 2, 3, 4].map(|k| taken.iter().filter(|line| **line == n(path, k)).count());
        assert_eq!(of, [0, 1, 1, 1], "the first was taken by the older build");
    }

    /// Where the keeper leaves many transcripts, a tick asks it once for each, and after a minute it asks for each on one tick
    /// in that many. What it reads of each that it asks for is bounded, however long they are, and it reads none of the others.
    /// An error that is not this one ends the tick at the first, also with the same words.
    #[test]
    fn a_tick_asks_once_for_each_transcript_that_waits() {
        type Why = fn() -> io::Error;
        let words: Why = || io::Error::other(NotNow.to_string());
        for (why, most) in [((|| NotNow.into()) as Why, 40), (words, 1)] {
            let (home, paths) = followed("import-importer-many", 40);
            for path in &paths {
                std::fs::write(path, [alone(path, 1), alone(path, 2)].concat()).unwrap();
            }
            let says = |_: &str| Err(why());
            let mut keep = Asked::new(&says);
            let mut importer =
                Importer::start(home.folder(), "claude-code", no_resume, &mut keep).unwrap();
            // The part, and before it the head and what the choice of the file reads.
            let of_one = u64::try_from(2 * BOUNDS.part + BOUNDS.head).unwrap();
            let mut tick = || {
                let before = keep.asked;
                let read = importer.tick(&mut keep).read;
                let asked = keep.asked - before;
                let bound = of_one * u64::try_from(asked).unwrap();
                // An error ends the tick after it chose the file of each.
                assert!(read <= bound || most == 1, "{read} for {asked}");
                asked
            };
            for _ in 0..HEAD_TICKS {
                assert_eq!(tick(), most, "{}", why());
            }
            if most > 1 {
                for _ in 0..2 {
                    let asked: Vec<usize> = (0..HEAD_TICKS).map(|_| tick()).collect();
                    assert_eq!(asked.iter().sum::<usize>(), most, "{asked:?}");
                }
            }
        }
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
        // A look right behind a tick makes none either, and brings the next one no nearer.
        for _ in 1..PROGRESS_TICKS {
            assert_eq!(importer.look_again(&mut kept).said, Vec::<String>::new());
            assert_eq!(importer.tick(&mut kept).said, Vec::<String>::new());
        }
        assert_eq!(importer.look_again(&mut kept).said, Vec::<String>::new());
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
    /// a judgement refuses or whose lines the keeper leaves for later, does not take the session
    /// over, so the bound file that comes back is read on, and the copy is passed over.
    #[test]
    fn a_binding_moves_with_a_read_and_not_with_a_choice() {
        for is_left in [false, true] {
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
            if is_left {
                let mut later = TakesNone(|| NotNow.into());
                assert_eq!(told(importer.tick(&mut later)), (0, vec![]));
            } else {
                assert_eq!(
                    told(importer.tick_by(&mut kept, &judge)),
                    (0, vec![refused(&copy, &projects)])
                );
            }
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

        fn accounts_changed(&self) -> Option<u128> {
            Some(0)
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
            let body = progress(&observed);
            body.as_ref().map_or(Ok(()), taken)?;
            self.bodies.extend(body);
            if !part.bytes.is_empty() {
                self.lines.push(part.bytes.to_vec());
            }
            Ok(observed)
        }
    }

    /// A clock that stands at `millis` until a test moves it.
    fn clock_at(millis: i64) -> SimulatedClock {
        SimulatedClock::new(Timestamp::from_unix_millis(millis).unwrap())
    }

    /// A home with the folder to import `projects`, the grants of its tests, a keeper, a clock that
    /// a test moves and an importer that reads it.
    struct World {
        home: Home,
        projects: PathBuf,
        grants: Grants,
        kept: Logged,
        clock: SimulatedClock,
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
            let clock = clock_at(1_000_000_000);
            let importer = Importer::start(home.folder(), "claude-code", no_resume, &mut kept)
                .unwrap()
                .with_clock(Arc::new(clock.clone()));
            let mut world = Self {
                home,
                projects: folder,
                grants: Grants::default(),
                kept,
                clock,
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
                    .unwrap()
                    .with_clock(Arc::new(self.clock.clone()));
            died
        }

        /// A stop of the importer and a start from the home and the log.
        fn restart(&mut self) {
            self.importer.stop(&mut self.kept);
            self.importer =
                Importer::start(self.home.folder(), "claude-code", no_resume, &mut self.kept)
                    .unwrap()
                    .with_clock(Arc::new(self.clock.clone()));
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
                    .unwrap()
                    .with_clock(Arc::new(self.clock.clone()));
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
    /// folder is marked: one whose mode lets its owner nothing is refused, and one that an account
    /// that may read it holds open sharing nothing on Windows takes the mark of the folder and waits.
    /// What was written while the folder was refused is passed over once it opens, and a later line
    /// is read.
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
    /// and before any read. Where `another` gives bytes, a new file with them is put at that path
    /// first and is the one that is held.
    struct HoldingAt<'a> {
        grants: &'a Grants,
        at: PathBuf,
        hold: PathBuf,
        another: Option<Vec<u8>>,
        held: RefCell<Option<Shut>>,
    }

    impl Judge for HoldingAt<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.grants.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if what == What::Folder && path == self.at && self.held.borrow().is_none() {
                if let Some(bytes) = &self.another {
                    let folder = self.hold.is_dir();
                    std::fs::rename(&self.hold, self.hold.with_extension("aside")).unwrap();
                    if folder {
                        std::fs::create_dir(&self.hold).unwrap();
                    } else {
                        std::fs::write(&self.hold, bytes).unwrap();
                    }
                }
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
            another: None,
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

    /// D104. A bound transcript that does not open while a grant on it stands is refused and marked
    /// with its session, also where another program holds it, as its judgement is made beside that
    /// program: the line written meanwhile is passed over, and a later line is read.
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

    /// Holds the file at `path` as another program on Windows does that opened it and shares it with
    /// nobody, or that locked its bytes, as `locked` says. It is let go when it drops.
    #[cfg(windows)]
    fn held_by_another(path: &Path, locked: bool) -> std::fs::File {
        if !locked {
            return shut(path)._file;
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .unwrap();
        file.lock().unwrap();
        file
    }

    /// A transcript that another program holds waits for a later tick, whether it does not open or
    /// its bytes do not read, and whether it was read before or never: it is not marked, it is said
    /// once, and its session takes no other file. The tick reads every other transcript meanwhile.
    /// Once the program lets it go each of its lines is read, once.
    #[cfg(windows)]
    #[test]
    fn a_transcript_that_another_program_holds_waits_and_the_others_are_read() {
        for locked in [false, true] {
            let mut world = World::new(&format!("import-held-{locked}"), &["p-one"]);
            let session = world.session("p-one");
            append(&session, &n(&session, 2));
            let fresh = world.projects.join("p-one").join(OTHER);
            std::fs::write(&fresh, lines_of(&fresh, &[1, 2])).unwrap();
            // Each has another file of its session after it in the walk, and a third is free.
            for path in [&session, &fresh] {
                let copy = world.projects.join("p-two").join(path.file_name().unwrap());
                std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
                std::fs::write(&copy, lines_of(&copy, &[8, 9])).unwrap();
            }
            let free = many(&world.projects, 7..8, &[1, 2]);
            let before = world.importer.memory.bindings.clone();

            let held = [&session, &fresh].map(|path| held_by_another(path, locked));
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back), (1, 0), "{said:?}");
            let waits = |said: &[String]| said.iter().filter(|line| line.contains("waits")).count();
            assert_eq!(waits(&said), 2, "{said:?}");
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back, waits(&said)), (0, 0, 0), "{said:?}");
            let memory = &world.importer.memory;
            assert!(memory.marked.is_empty());
            let key = |path: &Path| path.file_stem().unwrap().to_str().unwrap().to_owned();
            assert_eq!(
                memory.bindings.get(&key(&session)),
                before.get(&key(&session))
            );
            assert_eq!(memory.bindings.get(&key(&fresh)), None);

            drop(held);
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back), (2, 0), "{said:?}");
            let mut taken: Vec<Vec<u8>> = world
                .lines()
                .split_inclusive(|&byte| byte == b'\n')
                .map(<[u8]>::to_vec)
                .collect();
            taken.sort();
            let mut all: Vec<Vec<u8>> = [&session, &fresh, &free[0]]
                .iter()
                .flat_map(|path| [n(path, 1), n(path, 2)])
                .collect();
            all.sort();
            assert_eq!(taken, all);
        }
    }

    /// Gives the folder or the file at `path` a DACL that lets the user and the system do all, and
    /// beside them what the entries `theirs` grant.
    #[cfg(windows)]
    fn granted_to(path: &Path, theirs: &str) {
        use crate::daemon::home::testing::acl;

        let down = if path.is_dir() { "OICI" } else { "" };
        acl::set_dacl(
            path,
            &format!(
                "D:P(A;{down};FA;;;{})(A;{down};FA;;;SY){theirs}",
                acl::user_text()
            ),
        );
    }

    /// Writes line 1 of the transcript at `path`, whose folders it makes.
    #[cfg(windows)]
    fn begun(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, n(path, 1)).unwrap();
    }

    /// What the importer says of the folder at `path` while it waits for the program that holds it.
    #[cfg(windows)]
    fn folder_waits(path: &Path) -> String {
        format!(
            "the folder {} waits, as another program holds it: what lies under it is read once that program lets it go",
            path.display()
        )
    }

    #[cfg(windows)]
    impl World {
        /// Moves the clock by `millis` milliseconds.
        fn pass(&self, millis: u64) {
            self.clock
                .advance(hive_core::time::Duration::from_millis(millis).unwrap());
        }
    }

    /// A folder that a program of the user holds waits: nothing is refused or marked for it, every
    /// other folder is read, and what was written meanwhile to each transcript under it, the one of
    /// a worker deeper down among them, is read once that program lets it go. It is said once for
    /// each hold.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_a_program_of_the_user_holds_waits_and_loses_nothing() {
        let mut world = World::new("import-held-folder", &["p-one"]);
        let folder = world.projects.join("p-one");
        granted_to(&folder, "");
        let session = world.session("p-one");
        let second = folder.join(OTHER);
        let worker = session
            .with_extension("")
            .join("subagents")
            .join("agent-a0000000000000001.jsonl");
        let free = world
            .projects
            .join("p-two")
            .join("30000000-0000-4000-8000-000000000003.jsonl");
        for path in [&second, &worker, &free] {
            begun(path);
        }
        let all = [session, second, worker, free];
        assert_eq!(world.tick(), (3, 0, Vec::new()));
        let before = world.importer.memory.clone();
        for k in 2..=3 {
            let held = shut(&folder);
            for path in &all {
                append(path, &n(path, k));
            }
            assert_eq!(world.tick(), (1, 0, vec![folder_waits(&folder)]));
            world.pass(5_000);
            assert_eq!(world.tick(), (0, 0, Vec::new()));
            assert_eq!(world.importer.memory.marked, before.marked);
            assert_eq!(world.importer.memory.bindings, before.bindings);
            drop(held);
            assert_eq!(world.tick(), (3, 0, Vec::new()));
        }
        let sorted = |bytes: &[u8]| {
            let mut lines: Vec<Vec<u8>> = bytes
                .split_inclusive(|&byte| byte == b'\n')
                .map(<[u8]>::to_vec)
                .collect();
            lines.sort();
            lines
        };
        let whole: Vec<u8> = all
            .iter()
            .flat_map(|path| lines_of(path, &[1, 2, 3]))
            .collect();
        assert_eq!(sorted(&world.lines()), sorted(&whole));
    }

    /// The wait for a held folder has an end: one that is held for longer than a minute by the clock
    /// is refused and marked, said once, and so stays until it opens, and what was written until
    /// then is passed over. A tick that finds the folder free ends the hold, so that a later one
    /// waits its own minute, and a clock that was set back begins the minute anew.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_is_held_for_longer_than_a_minute_is_refused_and_marked() {
        let mut world = World::new("import-held-most", &["p-one"]);
        let folder = world.projects.join("p-one");
        granted_to(&folder, "");
        let session = world.session("p-one");
        for k in 2..=3 {
            let held = shut(&folder);
            append(&session, &n(&session, k));
            assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]), "{k}");
            world.pass(40_000);
            assert_eq!(world.tick(), (0, 0, Vec::new()), "{k}");
            drop(held);
            assert_eq!(world.tick(), (1, 0, Vec::new()), "{k}");
        }
        let held = shut(&folder);
        append(&session, &n(&session, 4));
        assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]));
        world.pass(30_000);
        assert_eq!(world.tick(), (0, 0, Vec::new()));
        let back = clock_at(5_000);
        world.importer.clock = Arc::new(back.clone());
        world.clock = back;
        assert_eq!(world.tick(), (0, 0, Vec::new()));
        world.pass(60_000);
        assert_eq!(world.tick(), (0, 0, Vec::new()));
        world.pass(1);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back, said.len()), (0, 0, 1), "{said:?}");
        assert!(
            said[0].contains(&*folder.to_string_lossy())
                && said[0].contains("is passed over")
                && said[0].contains("for longer than a minute"),
            "{said:?}"
        );
        append(&session, &n(&session, 5));
        assert_eq!(world.tick(), (0, 0, Vec::new()));
        drop(held);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&session, &n(&session, 6));
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 2, 3, 6]));
    }

    /// A held folder waits only where no other account can be the one that holds it. One that another
    /// account may list, traverse or delete, by a right on it or on the folder above it, is refused
    /// at once and marked, a folder of the walk as a listed one, and what was written meanwhile is
    /// passed over. A right that lets no one hold a folder keeps none from its wait.
    #[cfg(windows)]
    #[test]
    fn a_held_folder_that_another_account_could_hold_is_refused_and_marked() {
        let cases = [
            ("no right", "", "", true),
            ("its attributes", "(A;;0x120080;;;BU)", "", true),
            ("to list", "(A;;0x1;;;BU)", "", false),
            ("to traverse", "(A;;0x20;;;BU)", "", false),
            ("to read", "(A;;GR;;;BU)", "", false),
            ("to delete it", "(A;;0x10000;;;BU)", "", false),
            ("to delete a child above", "", "(A;;0x40;;;BU)", false),
        ];
        for listed in [false, true] {
            for (at, (right, theirs, above, waits)) in cases.into_iter().enumerate() {
                let case = format!("{right}, listed {listed}");
                let mut world = World::new(&format!("import-held-right-{listed}-{at}"), &[]);
                let projects = world.home.folder().join("up").join("projects");
                let sub = projects.join("p-one").join("sub");
                let session = sub.join(SESSION);
                begun(&session);
                let folder = if listed { &projects } else { &sub };
                let over = folder.parent().unwrap();
                for path in [over, folder] {
                    granted_to(path, "");
                }
                assert!(folders::add(world.home.folder(), "claude-code", &projects).unwrap());
                assert_eq!(world.tick().0, 1, "{case}");

                granted_to(over, above);
                granted_to(folder, theirs);
                let held = shut(folder);
                append(&session, &n(&session, 2));
                let (parts, back, said) = world.tick();
                assert_eq!((parts, back, said.len()), (0, 0, 1), "{case}: {said:?}");
                assert_eq!(said[0] == folder_waits(folder), waits, "{case}: {said:?}");
                assert!(
                    said[0].contains(&*folder.to_string_lossy()),
                    "{case}: {said:?}"
                );
                drop(held);
                for path in [over, folder] {
                    granted_to(path, "");
                }
                let (parts, back, said) = world.tick();
                let expected = if waits { (1, 0) } else { (0, 1) };
                assert_eq!((parts, back), expected, "{case}: {said:?}");
                append(&session, &n(&session, 3));
                assert_eq!(world.tick().0, 1, "{case}");
                let read: &[u32] = if waits { &[1, 2, 3] } else { &[1, 3] };
                assert_eq!(world.lines(), lines_of(&session, read), "{case}");
            }
        }
    }

    /// A program that comes to hold a folder after the walk looked into it, and before the reads of
    /// the tick, is asked for as one that the walk finds: where no other account can be the one that
    /// holds the folder, each grown transcript in it and one that no tick read yet wait with no mark,
    /// the next look finds the folder held, and nothing is lost; and where one could be, each is
    /// refused and marked. A worker deeper down, whose own folder opens, is read in the same tick.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_is_held_between_the_walk_and_the_reads_waits_as_one_that_the_walk_finds() {
        let cases = [
            ("no right", false, "", "", true),
            ("no right, listed", true, "", "", true),
            ("to list", false, "(A;;0x1;;;BU)", "", false),
            ("to list, listed", true, "(A;;0x1;;;BU)", "", false),
            (
                "to delete a child above",
                false,
                "",
                "(A;;0x40;;;BU)",
                false,
            ),
        ];
        for (at, (case, listed, theirs, above, waited)) in cases.into_iter().enumerate() {
            let mut world = World::new(&format!("import-held-between-{at}"), &[]);
            let projects = world.home.folder().join("up").join("projects");
            let sub = projects.join("p-one").join("sub");
            let folder = if listed { &projects } else { &sub };
            let over = folder.parent().unwrap();
            let last = projects.join("p-two");
            std::fs::create_dir_all(&last).unwrap();
            let names = [SESSION, OTHER, "30000000-0000-4000-8000-000000000003.jsonl"];
            let [session, second, fresh] = names.map(|name| folder.join(name));
            // Of another session, whose lines differ from those of the others.
            let worker = folder
                .join("40000000-0000-4000-8000-000000000004")
                .join("subagents")
                .join("agent-a0000000000000001.jsonl");
            let all = [&session, &second, &worker];
            for path in all {
                begun(path);
            }
            for path in [over, folder] {
                granted_to(path, "");
            }
            assert!(folders::add(world.home.folder(), "claude-code", &projects).unwrap());
            assert_eq!(world.tick().0, 3, "{case}");
            let before = world.importer.memory.clone();

            granted_to(over, above);
            granted_to(folder, theirs);
            begun(&fresh);
            for path in all.into_iter().chain([&fresh]) {
                append(path, &n(path, 2));
            }
            let holding = HoldingAt {
                grants: &world.grants,
                at: last,
                hold: folder.clone(),
                another: None,
                held: RefCell::new(None),
            };
            let ticked = world.importer.tick_by(&mut world.kept, &holding);
            let held = holding.held.take();
            assert!(held.is_some(), "{case}");
            assert_eq!(ticked.parts, 1, "{case}: {:?}", ticked.said);
            let keys = names.map(|name| name.strip_suffix(".jsonl").unwrap());
            if waited {
                // The one that no session is bound to is tried before the reads.
                let mut said = ticked.said;
                said.sort();
                assert_eq!(said, keys.map(waits), "{case}");
                assert_eq!(world.importer.memory.marked, before.marked, "{case}");
                assert_eq!(world.importer.memory.bindings, before.bindings, "{case}");
                assert_eq!(world.tick(), (0, 0, vec![folder_waits(folder)]), "{case}");
            } else {
                assert_eq!(ticked.said.len(), 3, "{case}: {:?}", ticked.said);
                for line in &ticked.said {
                    assert!(line.contains("does not open at its read"), "{case}: {line}");
                }
            }
            drop(held);
            for path in [over, folder] {
                granted_to(path, "");
            }
            let (parts, back, said) = world.tick();
            let expected = if waited { (3, 0) } else { (0, 3) };
            assert_eq!((parts, back), expected, "{case}: {said:?}");
            for path in [&session, &second, &fresh] {
                append(path, &n(path, 3));
            }
            assert_eq!(world.tick().0, 3, "{case}");
            let read = world.lines();
            for (path, before) in [(&session, 1), (&second, 1), (&fresh, 0)] {
                for k in 1..=3 {
                    let taken = read
                        .split_inclusive(|&byte| byte == b'\n')
                        .any(|line| line == n(path, k));
                    assert_eq!(taken, waited || k <= before || k == 3, "{case}, line {k}");
                }
            }
        }
    }

    /// A mark that stands on a folder as a program comes to hold it between the walk and the reads
    /// is not lost: the walk handed it to each transcript under the folder, and each keeps it while
    /// it waits, so what was written while the folder was refused is passed over after the hold.
    #[cfg(windows)]
    #[test]
    fn a_mark_on_a_folder_that_is_held_between_the_walk_and_the_reads_stays() {
        let mut world = World::new("import-held-between-mark", &["p-one"]);
        let folder = world.projects.join("p-one");
        granted_to(&folder, "");
        std::fs::create_dir_all(world.projects.join("p-two")).unwrap();
        let session = world.session("p-one");
        let fresh = folder.join(OTHER);
        world.grants.grant(&folder);
        append(&session, &n(&session, 2));
        begun(&fresh);
        assert_eq!(world.tick().0, 0);
        world.grants.take(&folder);
        let holding = HoldingAt {
            grants: &world.grants,
            at: world.projects.join("p-two"),
            hold: folder,
            another: None,
            held: RefCell::new(None),
        };
        let ticked = world.importer.tick_by(&mut world.kept, &holding);
        assert!(holding.held.borrow().is_some());
        drop(holding);
        assert_eq!(
            (ticked.parts, ticked.said.len()),
            (0, 2),
            "{:?}",
            ticked.said
        );
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 2), "{said:?}");
        for path in [&session, &fresh] {
            append(path, &n(path, 3));
        }
        assert_eq!(world.tick().0, 2);
        let mut all = lines_of(&session, &[1, 3]);
        all.extend(n(&fresh, 3));
        assert_eq!(world.lines(), all);
    }

    /// Another folder that comes to the path of the one that the walk looked into, and is held there,
    /// lets no transcript wait: the file is gone from its path, nothing is refused, marked or said
    /// for it, and the next look finds it where it lies.
    #[cfg(windows)]
    #[test]
    fn another_folder_that_is_held_at_the_path_of_a_transcript_lets_it_not_wait() {
        let mut world = World::new("import-held-another-folder", &["p-one"]);
        let session = world.session("p-one");
        std::fs::create_dir_all(world.projects.join("p-two")).unwrap();
        append(&session, &n(&session, 2));
        let holding = HoldingAt {
            grants: &world.grants,
            at: world.projects.join("p-two"),
            hold: world.projects.join("p-one"),
            another: Some(Vec::new()),
            held: RefCell::new(None),
        };
        let ticked = world.importer.tick_by(&mut world.kept, &holding);
        assert!(holding.held.borrow().is_some());
        drop(holding);
        assert_eq!((ticked.parts, ticked.said), (0, Vec::new()));
        assert!(world.importer.memory.marked.is_empty());
        assert_eq!(world.tick(), (1, 0, Vec::new()));
        assert_eq!(world.lines(), lines_of(&session, &[1, 2]));
    }

    /// The minute of a held folder goes on through a tick that does not come to it, as the folder
    /// above it is held or refused, or as the tick ends early for want of open files.
    #[cfg(windows)]
    #[test]
    fn a_tick_that_does_not_come_to_a_held_folder_ends_no_hold() {
        for between in ["held", "refused", "early"] {
            let mut world = World::new(&format!("import-held-over-{between}"), &[]);
            let over = world.projects.join("p-one");
            let folder = over.join("sub");
            let session = folder.join(SESSION);
            begun(&session);
            for path in [&over, &folder] {
                granted_to(path, "");
            }
            assert_eq!(world.tick().0, 1, "{between}");
            let held = shut(&folder);
            append(&session, &n(&session, 2));
            assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]));
            world.pass(40_000);
            let said = match between {
                "held" => {
                    let _over = shut(&over);
                    world.tick().2
                }
                "refused" => {
                    world.grants.grant(&over);
                    let said = world.tick().2;
                    world.grants.take(&over);
                    said
                }
                // At each open on the way to it, at its own and at that beside its holder.
                _ => {
                    let mut said = Vec::new();
                    for opens in 0.. {
                        let one = open::but_one(opens, || world.tick()).2;
                        if one.is_empty() {
                            break;
                        }
                        said.extend(one);
                    }
                    assert!(said.iter().all(|line| early(std::slice::from_ref(line))));
                    said
                }
            };
            assert!(!said.is_empty(), "{between}");
            assert_eq!(early(&said), between == "early", "{between}: {said:?}");
            assert!(
                !said.contains(&folder_waits(&folder)),
                "{between}: {said:?}"
            );
            world.pass(20_001);
            let (parts, _, said) = world.tick();
            assert_eq!((parts, said.len()), (0, 1), "{between}: {said:?}");
            assert!(
                said[0].contains("for longer than a minute"),
                "{between}: {said:?}"
            );
            drop(held);
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back), (0, 1), "{between}: {said:?}");
        }
    }

    /// The hold of a folder ends where a look finds it gone, by itself or with the folder above it,
    /// and that of a listed folder and of each folder under it where the listed folder is not there
    /// or is off the list: held again once it is back, it waits its own minute and is said again.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_went_and_came_back_waits_its_own_minute() {
        for gone in ["folder", "over", "listed", "over listed", "off", "over off"] {
            let mut world =
                World::new(&format!("import-held-gone-{}", gone.replace(' ', "-")), &[]);
            let over = world.projects.join("p-one");
            let sub = over.join("sub");
            let session = sub.join(SESSION);
            begun(&session);
            for path in [&world.projects, &over, &sub] {
                granted_to(path, "");
            }
            assert_eq!(world.tick().0, 1, "{gone}");
            let folder = if ["listed", "off"].contains(&gone) {
                world.projects.clone()
            } else {
                sub
            };
            let held = shut(&folder);
            assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]), "{gone}");
            world.pass(40_000);
            drop(held);
            let (home, listed) = (world.home.folder().to_owned(), world.projects.clone());
            let moved = match gone {
                "over" => &over,
                "over listed" => &listed,
                _ => &folder,
            };
            if gone.ends_with("off") {
                assert!(folders::remove(&home, "claude-code", &listed).unwrap());
                assert_eq!(world.tick().0, 0, "{gone}");
                assert!(folders::add(&home, "claude-code", &listed).unwrap());
            } else {
                let aside = home.join("aside");
                std::fs::rename(moved, &aside).unwrap();
                assert_eq!(world.tick().0, 0, "{gone}");
                std::fs::rename(&aside, moved).unwrap();
            }
            let held = shut(&folder);
            append(&session, &n(&session, 2));
            assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]), "{gone}");
            world.pass(40_000);
            assert_eq!(world.tick(), (0, 0, Vec::new()), "{gone}");
            drop(held);
            assert_eq!(world.tick().0, 1, "{gone}");
            assert_eq!(world.lines(), lines_of(&session, &[1, 2]), "{gone}");
        }
    }

    /// A listed folder that is away ends the holds under it and no other. A folder that is held for
    /// longer than a minute while another listed folder is away at each look is refused and marked, a
    /// listed one as one under it.
    #[cfg(windows)]
    #[test]
    fn a_listed_folder_that_is_away_ends_no_hold_of_another_one() {
        for which in ["listed", "under"] {
            let mut world = World::new(&format!("import-held-away-{which}"), &[]);
            let under = world.projects.join("p-one");
            let session = under.join(SESSION);
            begun(&session);
            for path in [&world.projects, &under] {
                granted_to(path, "");
            }
            let away = world.home.folder().join("away");
            assert!(folders::add(world.home.folder(), "claude-code", &away).unwrap());
            let (parts, _, said) = world.tick();
            assert_eq!(parts, 1, "{which}: {said:?}");
            let folder = if which == "listed" {
                world.projects.clone()
            } else {
                under
            };
            let held = shut(&folder);
            append(&session, &n(&session, 2));
            assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]), "{which}");
            world.pass(40_000);
            assert_eq!(world.tick(), (0, 0, Vec::new()), "{which}");
            world.pass(40_000);
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back, said.len()), (0, 0, 1), "{which}: {said:?}");
            assert!(said[0].contains("for longer than a minute"), "{said:?}");
            drop(held);
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back), (0, 1), "{which}: {said:?}");
            append(&session, &n(&session, 3));
            assert_eq!(world.tick().0, 1, "{which}");
            assert_eq!(world.lines(), lines_of(&session, &[1, 3]), "{which}");
        }
    }

    /// What lies under a held folder is judged anew once it opens, before a byte of it is read: a
    /// transcript or a folder that another account may write by a right that it got during the hold,
    /// and holds still, is refused, and what was written to it is never read.
    #[cfg(windows)]
    #[test]
    fn a_right_given_under_a_held_folder_refuses_once_it_opens() {
        for below in ["transcript", "folder"] {
            let mut world = World::new(&format!("import-held-below-{below}"), &[]);
            let folder = world.projects.join("p-one");
            let sub = folder.join("sub");
            let session = sub.join(SESSION);
            begun(&session);
            granted_to(&folder, "");
            assert_eq!(world.tick().0, 1, "{below}");
            let at = if below == "folder" { &sub } else { &session };
            let held = shut(&folder);
            granted_to(at, "(A;;FA;;;BU)");
            append(&session, &n(&session, 2));
            assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]), "{below}");
            drop(held);
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back, said.len()), (0, 0, 1), "{below}: {said:?}");
            assert!(said[0].contains("is passed over"), "{below}: {said:?}");
            granted_to(at, "");
            let (parts, back, said) = world.tick();
            assert_eq!((parts, back), (0, 1), "{below}: {said:?}");
            append(&session, &n(&session, 3));
            assert_eq!(world.tick().0, 1, "{below}");
            assert_eq!(world.lines(), lines_of(&session, &[1, 3]), "{below}");
        }
    }

    /// The session of a transcript under a held folder takes no other file meanwhile, as a copy that
    /// lies elsewhere; and a marked folder over a held one keeps its mark, so that a transcript that
    /// it holds is read on from its end once it opens.
    #[cfg(windows)]
    #[test]
    fn a_session_under_a_held_folder_takes_no_other_file_and_a_mark_over_it_stays() {
        let mut world = World::new("import-held-copy", &["p-one"]);
        let folder = world.projects.join("p-one");
        granted_to(&folder, "");
        let session = world.session("p-one");
        let copy = world.session("p-two");
        let held = shut(&folder);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(&copy, lines_of(&copy, &[1, 8])).unwrap();
        append(&session, &n(&session, 2));
        assert_eq!(world.tick(), (0, 0, vec![folder_waits(&folder)]));
        drop(held);
        assert_eq!(world.tick(), (1, 0, vec![twice(&copy, &session)]));
        assert_eq!(world.lines(), lines_of(&session, &[1, 2]));

        let sub = folder.join("sub");
        let fresh = sub.join(OTHER);
        begun(&fresh);
        world.grants.grant(&folder);
        assert_eq!(world.tick().0, 0);
        world.grants.take(&folder);
        let held = shut(&sub);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 0), "{said:?}");
        assert!(said.contains(&folder_waits(&sub)), "{said:?}");
        drop(held);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back), (0, 1), "{said:?}");
        append(&fresh, &n(&fresh, 2));
        assert_eq!(world.tick().0, 1);
        let mut all = lines_of(&session, &[1, 2]);
        all.extend(n(&fresh, 2));
        assert_eq!(world.lines(), all);
    }

    /// A want of open files says nothing of a folder that another program holds, at whichever open
    /// it comes, those of the look beside that program among them, at the walk and at a read: the
    /// tick ends early, and nothing is refused or marked.
    #[cfg(windows)]
    #[test]
    fn a_want_of_open_files_beside_a_program_that_holds_a_folder_marks_nothing() {
        for listed in [false, true] {
            let mut world = World::new(&format!("import-held-folder-want-{listed}"), &["p-one"]);
            let folder = if listed {
                world.projects.clone()
            } else {
                world.projects.join("p-one")
            };
            granted_to(&folder, "");
            let session = world.session("p-one");
            append(&session, &n(&session, 2));
            let before = world.importer.memory.clone();
            let held = shut(&folder);
            let mut ended_early = 0;
            for opens in 0.. {
                let (parts, back, said) = open::but_one(opens, || world.tick());
                assert_eq!((parts, back), (0, 0), "{listed}, {opens}: {said:?}");
                let memory = &world.importer.memory;
                assert_eq!(memory.marked, before.marked, "{listed}, {opens}: {said:?}");
                assert_eq!(
                    memory.bindings, before.bindings,
                    "{listed}, {opens}: {said:?}"
                );
                if !early(&said) {
                    assert_eq!(said, [folder_waits(&folder)], "{listed}, {opens}");
                    break;
                }
                assert_eq!(said.len(), 1, "{listed}, {opens}: {said:?}");
                ended_early += 1;
            }
            // The open of the folder and the look beside the program that holds it.
            assert!(ended_early > 1, "{listed}: {ended_early}");
            drop(held);
            assert_eq!(world.tick().0, 1, "{listed}");
            assert_eq!(world.lines(), lines_of(&session, &[1, 2]), "{listed}");
        }

        let mut world = World::new("import-held-folder-want-read", &["p-one"]);
        let folder = world.projects.join("p-one");
        granted_to(&folder, "");
        std::fs::create_dir_all(world.projects.join("p-two")).unwrap();
        let session = world.session("p-one");
        append(&session, &n(&session, 2));
        let before = world.importer.memory.clone();
        let mut held_early = 0;
        for opens in 0.. {
            let holding = HoldingAt {
                grants: &world.grants,
                at: world.projects.join("p-two"),
                hold: folder.clone(),
                another: None,
                held: RefCell::new(None),
            };
            let (importer, kept) = (&mut world.importer, &mut world.kept);
            let ticked = open::but_one(opens, || importer.tick_by(kept, &holding));
            assert_eq!(ticked.parts, 0, "{opens}: {:?}", ticked.said);
            assert_eq!(ticked.said.len(), 1, "{opens}: {:?}", ticked.said);
            let memory = &world.importer.memory;
            assert_eq!(memory.marked, before.marked, "{opens}: {:?}", ticked.said);
            assert_eq!(
                memory.bindings, before.bindings,
                "{opens}: {:?}",
                ticked.said
            );
            if !early(&ticked.said) {
                assert_eq!(
                    ticked.said,
                    [waits(SESSION.strip_suffix(".jsonl").unwrap())]
                );
                break;
            }
            held_early += u32::from(holding.held.borrow().is_some());
        }
        // The two opens of the folder, the look at the folder above it and the one beside it.
        assert!(held_early > 3, "{held_early}");
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 2]));
    }

    /// A want of open files says nothing of a transcript that another program holds either, at
    /// whichever open it comes, those of the look beside that program among them: the tick ends
    /// early, and nothing is refused, marked or given to another file of the session.
    #[cfg(windows)]
    #[test]
    fn a_want_of_open_files_beside_a_program_that_holds_a_transcript_marks_nothing() {
        let mut world = World::new("import-held-want", &["p-one"]);
        let session = world.session("p-one");
        append(&session, &n(&session, 2));
        let fresh = world.projects.join("p-one").join(OTHER);
        std::fs::write(&fresh, lines_of(&fresh, &[1, 2])).unwrap();
        for path in [&session, &fresh] {
            let copy = world.projects.join("p-two").join(path.file_name().unwrap());
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::write(&copy, lines_of(&copy, &[8, 9])).unwrap();
        }
        let before = world.importer.memory.clone();
        let held = [&session, &fresh].map(|path| held_by_another(path, false));
        let mut ended_early = 0;
        for opens in 0.. {
            let (parts, back, said) = open::but_one(opens, || world.tick());
            assert_eq!((parts, back), (0, 0), "{opens}: {said:?}");
            let memory = &world.importer.memory;
            assert_eq!(memory.marked, before.marked, "{opens}: {said:?}");
            assert_eq!(memory.bindings, before.bindings, "{opens}: {said:?}");
            assert!(
                !said.iter().any(|line| line.contains("refused")),
                "{said:?}"
            );
            if !early(&said) {
                break;
            }
            ended_early += 1;
        }
        // The walks of the list and of three folders, the look beside each of the two at the walk,
        // and the open and the look beside it, which opens its folder, at each read.
        assert!(ended_early > 9, "{ended_early}");
        drop(held);
        assert_eq!(world.tick().0, 2);
        let mut all = lines_of(&session, &[1, 2]);
        all.extend(lines_of(&fresh, &[1, 2]));
        assert_eq!(world.lines(), all);
    }

    /// A transcript that another program holds is said once while it holds it, though it did not
    /// grow and is tried again on one tick of each minute alone, and again where another holds it
    /// after it was read.
    #[cfg(windows)]
    #[test]
    fn a_transcript_that_another_program_holds_is_said_once_for_each_hold() {
        let mut world = World::new("import-held-said", &["p-one"]);
        let session = world.session("p-one");
        for locked in [false, true] {
            let held = held_by_another(&session, locked);
            let mut said = Vec::new();
            for _ in 0..3 * HEAD_TICKS {
                said.extend(world.tick().2);
            }
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].contains("waits"), "{said:?}");
            drop(held);
            for _ in 0..HEAD_TICKS {
                assert_eq!(world.tick().2, Vec::<String>::new());
            }
        }
        assert!(world.importer.memory.marked.is_empty());
    }

    /// Another file that lies at the path of a transcript at its read is not the one that the walk
    /// found, also where another program holds it: nothing is said to wait and nothing is marked, and
    /// the next tick takes it for the file that it is.
    #[cfg(windows)]
    #[test]
    fn another_file_that_a_program_holds_at_the_path_of_a_transcript_does_not_wait() {
        let mut world = World::new("import-held-another", &["p-one"]);
        let session = world.session("p-one");
        std::fs::create_dir_all(world.projects.join("p-two")).unwrap();
        append(&session, &n(&session, 2));
        let holding = HoldingAt {
            grants: &world.grants,
            at: world.projects.join("p-two"),
            hold: session.clone(),
            another: Some(lines_of(&session, &[1, 2, 3])),
            held: RefCell::new(None),
        };
        let ticked = world.importer.tick_by(&mut world.kept, &holding);
        assert!(holding.held.borrow().is_some());
        drop(holding);
        assert_eq!((ticked.parts, ticked.said), (0, Vec::new()));
        assert!(world.importer.memory.marked.is_empty());
        assert_eq!(world.tick().0, 1);
        assert_eq!(world.lines(), lines_of(&session, &[1, 2, 3]));
    }

    /// A transcript that another program comes to hold between the walk and its read waits as one
    /// that the walk found held does, and one that is marked keeps its mark while it waits.
    #[cfg(windows)]
    #[test]
    fn a_transcript_that_another_program_holds_at_its_read_waits_with_its_mark() {
        for marked in [false, true] {
            let mut world = World::new(&format!("import-held-read-{marked}"), &["p-one"]);
            let session = world.session("p-one");
            std::fs::create_dir_all(world.projects.join("p-two")).unwrap();
            if marked {
                world.grants.grant(&session);
            }
            append(&session, &n(&session, 2));
            if marked {
                assert_eq!(world.tick().0, 0);
                world.grants.take(&session);
            }
            let holding = HoldingAt {
                grants: &world.grants,
                at: world.projects.join("p-two"),
                hold: session.clone(),
                another: None,
                held: RefCell::new(None),
            };
            let ticked = world.importer.tick_by(&mut world.kept, &holding);
            assert!(holding.held.borrow().is_some());
            drop(holding);
            assert_eq!(ticked.parts, 0, "{:?}", ticked.said);
            assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
            assert!(ticked.said[0].contains("waits"), "{:?}", ticked.said);
            assert_eq!(world.importer.memory.marked.len(), usize::from(marked));
            let (parts, back, said) = world.tick();
            let expected = if marked { (0, 1) } else { (1, 0) };
            assert_eq!((parts, back), expected, "{said:?}");
            append(&session, &n(&session, 3));
            assert_eq!(world.tick().0, 1);
            let read: &[u32] = if marked { &[1, 3] } else { &[1, 2, 3] };
            assert_eq!(world.lines(), lines_of(&session, read));
        }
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

    /// The transcripts of the sessions `sessions`, by their numbers, in project folders of fifty
    /// each under `projects`, each with the lines `ks`, in the order of the walk.
    fn many(projects: &Path, sessions: std::ops::Range<u32>, ks: &[u32]) -> Vec<PathBuf> {
        sessions
            .map(|session| {
                let folder = projects.join(format!("p-{:03}", session / 50));
                let path = folder.join(format!("50000000-0000-4000-8000-{session:012}.jsonl"));
                std::fs::create_dir_all(folder).unwrap();
                std::fs::write(&path, lines_of(&path, ks)).unwrap();
                path
            })
            .collect()
    }

    /// The import of a folder of far more transcripts than the process may open files holds one of
    /// them open at a time, and nothing beside it at a read; the walk holds the folders on its way
    /// down. Every one is read on the first tick, and nothing is said.
    #[test]
    fn one_transcript_is_open_at_a_time_however_many_there_are() {
        struct Counting<'a>(&'a Grants, Cell<usize>);
        impl Judge for Counting<'_> {
            fn way(&self, folder: &Path) -> io::Result<()> {
                self.0.way(folder)
            }

            fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
                if matches!(what, What::Read | What::After) {
                    self.1.set(self.1.get().max(open::held()));
                }
                self.0.judge(handle, path, what)
            }
        }
        let mut world = World::new("import-many", &[]);
        let paths = many(&world.projects, 0..1200, &[1, 2]);
        let judge = Counting(&world.grants, Cell::new(0));
        let (ticked, most) = within(16, || world.importer.tick_by(&mut world.kept, &judge));
        assert_eq!((ticked.parts, ticked.said), (1200, Vec::new()));
        assert_eq!(judge.1.get(), 1, "the handles that are open at a read");
        assert!(most <= 4, "{most} handles were open at once");
        let lines: Vec<u8> = paths
            .iter()
            .flat_map(|path| lines_of(path, &[1, 2]))
            .collect();
        assert!(
            world.lines() == lines,
            "each line once, in the order of the walk"
        );
        let (ticked, most) = within(16, || world.tick());
        assert_eq!(ticked, (0, 0, Vec::new()));
        assert!(most <= 4, "{most} handles were open at once");
    }

    /// A transcript that was refused before its first read, and that passes later, is read on from
    /// its end with a progress that the store takes, and the transcripts after it are read as well.
    #[test]
    fn a_transcript_refused_before_its_first_read_does_not_stop_the_import() {
        let mut world = World::new("import-refused-first", &[]);
        let paths = many(&world.projects, 0..3, &[1, 2]);
        world.grants.grant(&paths[0]);
        world.grants.grant(&paths[1]);
        assert_eq!(world.tick().0, 1);
        world.grants.take(&paths[0]);
        world.grants.take(&paths[1]);
        let later = many(&world.projects, 3..4, &[1]);
        let (parts, back, said) = world.tick();
        assert_eq!((parts, back, said.len()), (1, 2, 2), "{said:?}");
        world.restart();
        for path in &paths {
            append(path, &n(path, 3));
        }
        assert_eq!(world.tick(), (3, 0, Vec::new()));
        let read = [
            lines_of(&paths[2], &[1, 2]),
            n(&later[0], 1),
            n(&paths[0], 3),
            n(&paths[1], 3),
            n(&paths[2], 3),
        ];
        assert_eq!(world.lines(), read.concat());
    }

    /// A tick that meets the limit of open files loses nothing for good: once there is room again,
    /// after a start or without one, every line of every transcript is read, each once.
    #[test]
    fn a_tick_at_the_limit_of_open_files_loses_nothing() {
        let mut world = World::new("import-limit", &[]);
        let paths = many(&world.projects, 0..60, &[1, 2]);
        for limit in 0..12 {
            let _ = within(limit, || world.tick());
        }
        world.restart();
        for _ in 0..3 {
            world.tick();
        }
        let mut read: Vec<Vec<u8>> = world
            .lines()
            .split_inclusive(|&byte| byte == b'\n')
            .map(<[u8]>::to_vec)
            .collect();
        read.sort();
        let mut lines: Vec<Vec<u8>> = paths
            .iter()
            .flat_map(|path| [n(path, 1), n(path, 2)])
            .collect();
        lines.sort();
        assert!(read == lines, "{} of {} lines", read.len(), lines.len());
    }

    /// The files that the memory of the importer of `world` marks, those of marked sessions among
    /// them.
    fn marked(world: &World) -> usize {
        let memory = &world.importer.memory;
        memory.marked.len() + (memory.bindings.values().filter(|session| session.marked)).count()
    }

    /// Whether the importer said that a tick ended early for want of open files.
    fn early(said: &[String]) -> bool {
        said.iter()
            .any(|line| line.contains("ended this look early"))
    }

    /// The lines that the keeper of `world` took, in the order of their bytes, and the lines `ks` of
    /// each transcript of `paths`, in the same order.
    fn taken_and_held(
        world: &World,
        paths: &[PathBuf],
        ks: &[u32],
    ) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let mut taken: Vec<Vec<u8>> = world
            .lines()
            .split_inclusive(|&byte| byte == b'\n')
            .map(<[u8]>::to_vec)
            .collect();
        let mut held: Vec<Vec<u8>> = paths
            .iter()
            .flat_map(|path| ks.iter().map(|&k| n(path, k)))
            .collect();
        taken.sort();
        held.sort();
        (taken, held)
    }

    /// The judgement of the system, for whose judgement `at`, counted from none over every one that
    /// a tick asks, the system has no more open files.
    struct Starved {
        looks: folders::Looks,
        at: u32,
        asked: Cell<u32>,
    }

    impl Starved {
        fn asks(&self) -> io::Result<()> {
            let asked = self.asked.replace(self.asked.get() + 1);
            if asked == self.at {
                return Err(no_more());
            }
            Ok(())
        }
    }

    impl Judge for Starved {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.asks()?;
            self.looks.way(folder)
        }

        fn accounts_changed(&self) -> Option<u128> {
            Some(0)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            self.asks()?;
            self.looks.judge(handle, path, what)
        }
    }

    /// Runs what it is given where the system gives as many opens as it is told, and refuses the next.
    type Refusal = fn(u64, &mut dyn FnMut());

    /// The ways in which the system refuses the open after those that it gives: every later one as
    /// well, and that one alone.
    const REFUSALS: [Refusal; 2] = [
        |opens, run| open::after(opens, run),
        |opens, run| open::but_one(opens, run),
    ];

    /// A want of open files says nothing of a transcript, wherever it comes: at each open and each
    /// listing of a tick, alone and with every open after it, and at each of its judgements, of the way, a folder and a transcript,
    /// before a read and after one. The tick says so and ends, it marks and refuses nothing, and
    /// every line is read once in the end.
    #[test]
    fn a_want_of_open_files_marks_nothing_wherever_it_comes() {
        for (mode, judged) in [(0, false), (1, false), (0, true)] {
            let name = format!("import-want-{mode}-{judged}");
            let mut world = World::new(&name, &[]);
            let paths = many(&world.projects, 0..3, &[1, 2]);
            let late = world.projects.join("p-late").join("inner");
            std::fs::create_dir_all(&late).unwrap();
            let mut ended = 0;
            loop {
                let judge = Starved {
                    looks: folders::Looks::default(),
                    at: if judged { ended } else { u32::MAX },
                    asked: Cell::new(0),
                };
                // Each tick finds something to read in each file.
                for path in &paths {
                    append(path, &n(path, 3 + ended));
                }
                let opens = if judged { u64::MAX } else { u64::from(ended) };
                let mut ticked = Ticked::default();
                REFUSALS[mode](opens, &mut || {
                    ticked = world.importer.tick_by(&mut world.kept, &judge);
                });
                assert_eq!(marked(&world), 0, "{mode} {judged} {ended}");
                assert!(world.importer.refused.is_empty(), "{judged} {ended}");
                if !early(&ticked.said) {
                    assert_eq!(ticked.said, Vec::<String>::new(), "{judged} {ended}");
                    break;
                }
                if judged {
                    assert_eq!(judge.asked.get(), ended + 1, "the tick ends at the want");
                }
                assert_eq!(ticked.said.len(), 1, "{:?}", ticked.said);
                ended += 1;
            }
            assert!(ended > 12, "{judged}: {ended} ticks ended early");
            let ks: Vec<u32> = (1..=3 + ended).collect();
            let (taken, held) = taken_and_held(&world, &paths, &ks);
            assert!(taken == held, "{} of {} lines", taken.len(), held.len());
        }
    }

    /// A folder that a walk saw refused before the walk ended early for want of open files is
    /// marked, with the session under it, in the home as well: what was written under the grant is
    /// passed over once the folder passes, though no whole tick saw it refused.
    #[test]
    fn what_a_walk_saw_refused_before_it_ended_early_is_kept() {
        struct Ends<'a>(&'a Grants, PathBuf);
        impl Judge for Ends<'_> {
            fn way(&self, folder: &Path) -> io::Result<()> {
                self.0.way(folder)
            }

            fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
                if path == self.1 {
                    return Err(no_more());
                }
                self.0.judge(handle, path, what)
            }

            fn walked(&self) {
                panic!("a walk that ended early is no whole one");
            }
        }
        let mut world = World::new("import-want-refused", &["p-one"]);
        let session = world.session("p-one");
        let folder = session.parent().unwrap().to_owned();
        let last = world.projects.join("p-two");
        std::fs::create_dir_all(&last).unwrap();
        world.grants.grant(&folder);
        append(&session, &n(&session, 2));
        let judge = Ends(&world.grants, last);
        let ticked = world.importer.tick_by(&mut world.kept, &judge);
        assert!(early(&ticked.said), "{:?}", ticked.said);
        assert_eq!((ticked.parts, marked(&world)), (0, 2));
        world.grants.take(&folder);
        starts(&mut world, None);
        let (_, back, said) = world.tick();
        assert_eq!(back, 1, "{said:?}");
        append(&session, &n(&session, 3));
        world.tick();
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
    }

    /// A want of open files gives a session to no other file of it, wherever it comes: a copy that
    /// the walk finds first does not take a session whose file the walk or the read did not reach,
    /// and where none is bound yet, the first of the walk is bound still.
    #[test]
    fn a_want_of_open_files_gives_no_session_to_another_file() {
        for (mode, bound) in [(0, false), (0, true), (1, false), (1, true)] {
            let mut opens = 0;
            loop {
                let mut world = World::new(&format!("import-want-copy-{opens}"), &[]);
                let first = world.session("p-one");
                let last = world.session("p-two");
                let session = if bound { &last } else { &first };
                for path in [&first, &last] {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                }
                std::fs::write(session, n(session, 1)).unwrap();
                if bound {
                    world.tick();
                }
                let other = if bound { &first } else { &last };
                std::fs::write(other, lines_of(other, &[1, 8, 9])).unwrap();
                append(session, &n(session, 2));
                let mut said = Vec::new();
                REFUSALS[mode](opens, &mut || said = world.tick().2);
                world.tick();
                append(session, &n(session, 3));
                world.tick();
                assert_eq!(
                    world.lines(),
                    lines_of(session, &[1, 2, 3]),
                    "{mode} {bound} {opens}"
                );
                if !early(&said) {
                    break;
                }
                opens += 1;
            }
            assert!(opens > 6, "{mode} {bound}: {opens} ticks ended early");
        }
    }

    /// A transcript that does not open at its read for a cause of its own is refused by a look at it,
    /// and where that look meets a want of open files it says nothing yet: the transcript is refused
    /// on a tick whose look reads. A want that comes after the refusal, as at the write of the mark,
    /// takes nothing of it back.
    #[cfg(unix)]
    #[test]
    fn a_look_at_a_transcript_that_does_not_open_waits_for_an_open_file() {
        use std::os::unix::fs::PermissionsExt as _;
        struct Closes<'a>(&'a Grants, &'a Path);
        impl Judge for Closes<'_> {
            fn way(&self, folder: &Path) -> io::Result<()> {
                self.0.way(folder)
            }

            fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
                self.0.judge(handle, path, what)
            }

            fn glimpsed(&self, _: &Path, _: Kind, own: Option<bool>) -> bool {
                own.expect("a refusal rests on a look that read the transcript and its owner")
            }

            fn walked(&self) {
                std::fs::set_permissions(self.1, std::fs::Permissions::from_mode(0o000)).unwrap();
            }
        }
        for refusal in REFUSALS {
            let (mut opens, mut waited) = (0, 0);
            loop {
                let mut world = World::new("import-want-look", &[]);
                let session = many(&world.projects, 0..1, &[1, 2]).remove(0);
                let mut said = Vec::new();
                refusal(opens, &mut || {
                    let judge = Closes(&world.grants, &session);
                    said = world.importer.tick_by(&mut world.kept, &judge).said;
                });
                let refused = said
                    .iter()
                    .any(|line| line.contains("does not open at its read"));
                assert_eq!(marked(&world), usize::from(refused), "{opens}: {said:?}");
                if !early(&said) {
                    assert!(refused, "{said:?}");
                    break;
                }
                waited += u64::from(!refused);
                opens += 1;
            }
            assert!(
                waited > 6,
                "{waited} of {opens} ticks ended before the refusal"
            );
        }
    }

    /// What another account, or the user, does to a transcript between the read that chose it for
    /// its session and the read that hands it on, while the tick holds another one open.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Between {
        /// Another file is put in its place.
        Replaced,
        /// A link to another file of the session is put in its place.
        #[cfg(unix)]
        Linked,
        /// It is removed.
        Gone,
        /// A grant lets another account write it, which does.
        Granted,
        /// It is cut to its first line.
        Cut,
    }

    /// The judgement of the grants of a test, which does `what` to the transcript `first` at the
    /// first judgement of a read of the transcript `second`.
    struct Doing<'a> {
        grants: &'a Grants,
        what: Between,
        first: PathBuf,
        second: PathBuf,
        done: Cell<bool>,
    }

    impl Judge for Doing<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.grants.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if what == What::Read && path == self.second && !self.done.replace(true) {
                let aside = self.first.with_extension("aside");
                match self.what {
                    Between::Replaced => {
                        std::fs::rename(&self.first, &aside).unwrap();
                        std::fs::write(&self.first, n(&self.first, 7)).unwrap();
                    }
                    #[cfg(unix)]
                    Between::Linked => {
                        std::fs::rename(&self.first, &aside).unwrap();
                        std::os::unix::fs::symlink(&aside, &self.first).unwrap();
                    }
                    Between::Gone => std::fs::rename(&self.first, &aside).unwrap(),
                    Between::Granted => {
                        self.grants.grant(&self.first);
                        append(&self.first, &n(&self.first, 7));
                    }
                    Between::Cut => {
                        let file = std::fs::OpenOptions::new().write(true).open(&self.first);
                        let first = u64::try_from(n(&self.first, 1).len()).unwrap();
                        file.unwrap().set_len(first).unwrap();
                    }
                }
            }
            self.grants.judge(handle, path, what)
        }
    }

    /// A transcript that the tick closed to read another is opened again under all that its first
    /// opening asked: a file, or a link, that was put in its place is not read; a grant that came
    /// meanwhile refuses it and marks it; one that is gone is not read; and one that was cut gives
    /// what it still holds.
    #[test]
    fn what_comes_between_two_openings_of_a_transcript_is_seen_at_the_second() {
        for (what, handed, marks) in [
            (Between::Replaced, &[][..], 0),
            #[cfg(unix)]
            (Between::Linked, &[][..], 0),
            (Between::Gone, &[][..], 0),
            (Between::Granted, &[][..], 1),
            (Between::Cut, &[1][..], 0),
        ] {
            let mut world = World::new(&format!("import-between-{what:?}").to_lowercase(), &[]);
            let paths = many(&world.projects, 0..2, &[1, 2]);
            let judge = Doing {
                grants: &world.grants,
                what,
                first: paths[0].clone(),
                second: paths[1].clone(),
                done: Cell::new(false),
            };
            let ticked = world.importer.tick_by(&mut world.kept, &judge);
            assert!(judge.done.get());
            let first = lines_of(&paths[0], handed);
            assert_eq!(
                world.lines(),
                [first, lines_of(&paths[1], &[1, 2])].concat(),
                "{what:?}: {:?}",
                ticked.said
            );
            assert_eq!(marked(&world), marks, "{what:?}");
        }
    }

    /// A line too long to hand on counts among the lines read and among those skipped, as each line
    /// that was passed over does, so that the lines of a progress are all the lines up to it.
    #[test]
    fn a_progress_counts_the_lines_that_were_passed_over() {
        let mut world = World::new("import-counted", &["p-one"]);
        let session = world.session("p-one");
        let length = std::fs::metadata(&session).unwrap().len();
        let long = std::fs::OpenOptions::new().write(true).open(&session);
        let end = length + u64::try_from(BOUNDS.line).unwrap();
        long.unwrap().set_len(end).unwrap();
        append(&session, b"\n");
        append(&session, &n(&session, 3));
        for _ in 0..3 {
            world.tick();
        }
        assert_eq!(world.lines(), lines_of(&session, &[1, 3]));
        let progress = world.importer.progressed.0.values().next().unwrap();
        assert_eq!((progress.lines, progress.skipped), (3, 1));
    }

    /// Stops the importer of `world`, writes the memory that `edit` makes of its own as an older
    /// build wrote it, which names no doubted files, and starts it again, in a home whose first folder
    /// was listed at `listed`.
    fn older(world: &mut World, listed: Option<u128>, edit: impl FnOnce(&mut Memory)) {
        world.importer.stop(&mut world.kept);
        let mut memory = world.importer.memory.clone();
        edit(&mut memory);
        memory.write(world.home.folder(), "claude-code").unwrap();
        let file = super::super::memory::file(world.home.folder(), "claude-code");
        let mut text: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert!(text.as_object_mut().unwrap().remove("doubted").is_some());
        std::fs::write(&file, text.to_string()).unwrap();
        starts(world, listed);
    }

    /// Starts the importer of `world` from its home and its log, with no stop, in a home whose
    /// first folder was listed at `listed`.
    fn starts(world: &mut World, listed: Option<u128>) {
        world.importer = Importer::start(
            world.home.folder(),
            "claude-code",
            no_resume,
            &mut world.kept,
        )
        .unwrap();
        world.importer.first_listed = listed;
    }

    /// The identity of the file or the folder at `path`.
    fn identity(path: &Path) -> Identity {
        match Handle::at(path).unwrap() {
            Opened::File(at) | Opened::Folder(at) => at.identity().unwrap(),
            Opened::Link | Opened::Other => {
                panic!("{} is neither a file nor a folder", path.display())
            }
        }
    }

    /// When the file at `path` was last changed in any way, where the system tells it.
    fn changed(path: &Path) -> Option<u128> {
        let Opened::File(file) = Handle::at(path).unwrap() else {
            panic!("{} is no file", path.display());
        };
        file.changed().unwrap()
    }

    /// Appends the line `k` to the file at `path` until the clock of the file system says that it
    /// changed after the file at `before` did.
    fn append_after(path: &Path, k: u32, before: &Path) {
        let length = std::fs::metadata(path).unwrap().len();
        loop {
            append(path, &n(path, k));
            if cfg!(windows) || changed(path) > changed(before) {
                return;
            }
            let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            file.set_len(length).unwrap();
        }
    }

    /// The body of the progress that an older build wrote of the transcript at `path` that holds
    /// the lines 1 to 3, where it handed on the first alone, `read` says how far it read, and
    /// `skipped` lines were passed over.
    fn older_progress(path: &Path, read: u64, skipped: u64) -> Value {
        let key = path.file_stem().unwrap().to_str().unwrap();
        let progress = Progress {
            resume: Resume::new("v1:l=1".to_owned()),
            followed: follow::Followed {
                read,
                head: follow::Head::of(&n(path, 1), BOUNDS.head),
                scanned: None,
            },
            lines: 1,
            skipped,
        };
        progress.body("claude-code", key)
    }

    /// The home that an older build left at the limit of open files, with the transcripts that it
    /// left so, and with what each holds beside: three that nothing changed since before the first
    /// folder was listed, one never read and marked, one read in part and marked with its session, and one
    /// whose rest it passed over; and the like of the first two that changed after.
    fn left_at_the_limit(name: &str) -> (World, Vec<PathBuf>, Option<u128>) {
        let mut world = World::new(name, &[]);
        let paths = many(&world.projects, 0..5, &[1, 2, 3]);
        let first = u64::try_from(n(&paths[0], 1).len()).unwrap();
        let whole = std::fs::metadata(&paths[0]).unwrap().len();
        append_after(&paths[3], 4, &paths[2]);
        append_after(&paths[4], 4, &paths[2]);
        let listed = changed(&paths[3]).min(changed(&paths[4]));
        world.kept.bodies = vec![
            older_progress(&paths[1], first, 0),
            older_progress(&paths[2], whole, 2),
            older_progress(&paths[4], first, 0),
        ];
        let bound = |path: &Path, marked: bool| {
            let key = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let binding = Binding {
                identity: identity(path),
                hint: path.to_owned(),
                above: vec![identity(&world.projects), identity(path.parent().unwrap())],
                marked,
                // No older build knew of this byte: one that is not 0 shows what becomes of it.
                from: 7,
            };
            (key, binding)
        };
        let bindings = [
            bound(&paths[1], true),
            bound(&paths[2], false),
            bound(&paths[4], true),
        ];
        let marks = [0, 1, 3, 4].map(|at| identity(&paths[at]));
        older(&mut world, listed, |memory| {
            memory.bindings = BTreeMap::from(bindings);
            memory.marked = BTreeSet::from(marks);
        });
        (world, paths, listed)
    }

    /// The lines that the import of the home of [`left_at_the_limit`] hands on: where the system
    /// tells when a file was changed, every line of the three that nothing changed that was not
    /// handed on before, and none that was; and nothing of the two that changed after, whose marks
    /// stay, as they do on Windows for each. A later line of each is read.
    fn left_lines(paths: &[PathBuf]) -> Vec<Vec<u8>> {
        let mut lines: Vec<Vec<u8>> = if cfg!(unix) {
            [
                lines_of(&paths[0], &[1, 2, 3]),
                lines_of(&paths[1], &[2, 3]),
                lines_of(&paths[2], &[2, 3]),
            ]
            .concat()
            .split_inclusive(|&byte| byte == b'\n')
            .map(<[u8]>::to_vec)
            .collect()
        } else {
            Vec::new()
        };
        lines.extend(paths.iter().map(|path| n(path, 5)));
        lines.sort();
        lines
    }

    /// A home that an older build left at the limit of open files goes on by itself at its first
    /// start: it takes up what the log says was read. A transcript that did not change since
    /// before the first folder was listed loses its mark, or goes back to where its rest was passed over, and
    /// each line that was not handed on is, once; one that changed after keeps its mark, is read on
    /// from its end and said; and the store takes every progress.
    #[test]
    fn a_home_that_an_older_build_left_at_the_limit_goes_on() {
        let (mut world, paths, listed) = left_at_the_limit("import-older");
        assert_eq!(world.importer.memory.doubted.len(), 5);
        let (_, back, said) = world.tick();
        assert_eq!(back, if cfg!(unix) { 2 } else { 4 }, "{said:?}");
        let again = said.iter().filter(|line| line.contains("an earlier build"));
        assert_eq!(again.count(), usize::from(cfg!(unix)), "{said:?}");
        let kept = Memory::read(world.home.folder(), "claude-code").unwrap();
        assert_eq!(
            (kept.older, &kept.doubted, &kept.marked),
            (false, &BTreeSet::new(), &BTreeSet::new())
        );
        // A transcript whose mark is let go is shown from its start, and one that is read on from its
        // end from there.
        let from = |path: &Path| {
            let key = path.file_stem().unwrap().to_str().unwrap();
            usize::try_from(kept.bindings[key].from).unwrap()
        };
        let end = |path: &Path| std::fs::read(path).unwrap().len();
        let shown = paths.iter().map(|path| from(path)).collect::<Vec<_>>();
        let (three, four) = (end(&paths[0]), end(&paths[3]));
        if cfg!(unix) {
            assert_eq!(shown, [0, 0, 0, four, four]);
        } else {
            assert_eq!(shown, [three, three, 7, four, four]);
        }
        assert_eq!(world.tick(), (0, 0, Vec::new()));
        for path in &paths {
            append(path, &n(path, 5));
        }
        world.importer.stop(&mut world.kept);
        starts(&mut world, listed);
        assert_eq!(world.tick(), (5, 0, Vec::new()));
        assert_eq!(taken_and_held(&world, &[], &[]).0, left_lines(&paths));
    }

    /// The home of an older build is put right whatever stops the first ticks: the memory that
    /// cannot be written after the progress was put back, a want of open files at each open of the
    /// tick in turn, and a daemon that is killed at the first part. No line is lost, and none is read
    /// twice after a stop. After a crash the lines of parts that carried no progress are read once
    /// more, as after every crash (the module doc, The progress in the log): the store holds their
    /// events once.
    #[test]
    fn a_home_of_an_older_build_is_put_right_whatever_stops_it() {
        let whole = |world: &mut World, paths: &[PathBuf]| {
            for _ in 0..2 {
                world.tick();
            }
            for path in paths {
                append(path, &n(path, 5));
            }
            world.tick();
            taken_and_held(world, &[], &[]).0
        };
        let (mut world, paths, listed) = left_at_the_limit("import-older-unwritten");
        let beside = unwritable(&world);
        assert_eq!(world.tick().0, 0);
        std::fs::remove_dir(beside).unwrap();
        starts(&mut world, listed);
        assert_eq!(whole(&mut world, &paths), left_lines(&paths));
        // A keeper that leaves every part for later: nothing went wrong, and each doubt stays until it takes them.
        let (mut world, paths, listed) = left_at_the_limit("import-older-waits");
        let mut later = TakesNone(|| NotNow.into());
        let ticked = world.importer.tick_by(&mut later, &world.grants);
        assert_eq!((ticked.parts, ticked.said), (0, Vec::new()));
        world.importer.first_listed = listed;
        assert_eq!(whole(&mut world, &paths), left_lines(&paths));
        let (mut world, paths, listed) = left_at_the_limit("import-older-killed");
        assert_eq!(world.killed(), cfg!(unix));
        world.importer.first_listed = listed;
        assert_eq!(whole(&mut world, &paths), left_lines(&paths));
        // A want at each open of the tick, alone and with every later one, and at each judgement.
        for (want, stops) in (0..3).flat_map(|want| [(want, true), (want, false)]) {
            let mut opens = 0;
            loop {
                let (mut world, paths, listed) = left_at_the_limit("import-older-want");
                let mut said = Vec::new();
                if let Some(refusal) = REFUSALS.get(want) {
                    refusal(u64::from(opens), &mut || said = world.tick().2);
                } else {
                    let judge = Starved {
                        looks: folders::Looks::default(),
                        at: opens,
                        asked: Cell::new(0),
                    };
                    said = world.importer.tick_by(&mut world.kept, &judge).said;
                }
                if stops {
                    world.importer.stop(&mut world.kept);
                }
                starts(&mut world, listed);
                let mut taken = whole(&mut world, &paths);
                if !stops {
                    let thrice = taken.windows(3).any(|of| of[0] == of[2]);
                    assert!(!thrice, "{want} {opens}: a line is read a third time");
                    taken.dedup();
                }
                assert_eq!(taken, left_lines(&paths), "{want} {opens}, a stop: {stops}");
                if !early(&said) {
                    break;
                }
                opens += 1;
            }
            assert!(opens > 12, "{want}: {opens} ticks ended early");
        }
    }

    /// The judgement of a transcript whose group may write it rests on the accounts, and a change of
    /// them changes nothing on the file: a mark of an older build on such a file goes only where the
    /// accounts did not change since before the first folder was listed, and where the system tells
    /// that. Where the group may not write the file, the accounts say nothing of it.
    #[cfg(unix)]
    #[test]
    fn a_mark_on_a_file_that_its_group_may_write_goes_by_the_accounts_as_well() {
        use std::os::unix::fs::PermissionsExt as _;
        struct Passing(Option<u128>);
        impl Judge for Passing {
            fn way(&self, _folder: &Path) -> io::Result<()> {
                Ok(())
            }

            fn judge(&self, _handle: &Handle, _path: &Path, _what: What) -> io::Result<()> {
                Ok(())
            }

            fn accounts_changed(&self) -> Option<u128> {
                self.0
            }
        }
        for (mode, after, goes) in [
            (0o600, None, true),
            (0o644, None, true),
            (0o644, Some(1), true),
            (0o664, None, false),
            (0o664, Some(1), false),
            (0o664, Some(0), false),
            (0o664, Some(-1), true),
            (0o620, Some(1), false),
        ] {
            let mut world = World::new("import-older-accounts", &[]);
            let session = many(&world.projects, 0..1, &[1, 2]).remove(0);
            std::fs::set_permissions(&session, std::fs::Permissions::from_mode(mode)).unwrap();
            let listed = changed(&session).unwrap() + 1;
            older(&mut world, Some(listed), |memory| {
                memory.marked = BTreeSet::from([identity(&session)]);
            });
            let judge = Passing(after.map(|after| listed.checked_add_signed(after).unwrap()));
            world.importer.tick_by(&mut world.kept, &judge);
            let lines = if goes {
                lines_of(&session, &[1, 2])
            } else {
                Vec::new()
            };
            assert_eq!(world.lines(), lines, "{mode:o}, accounts {after:?}");
        }
    }

    /// Another account that shares the group of the user may write a transcript at the first look,
    /// which refuses and marks it, and leaves the group then, which leaves no trace on the file. The
    /// mark is right, and it stays in the home of an older build, which says nothing of why it was
    /// set.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_mark_that_an_account_of_the_group_set_stays_when_the_account_leaves_it() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        let mut world = World::new("import-older-group", &[]);
        let session = many(&world.projects, 0..1, &[1, 2]).remove(0);
        std::fs::set_permissions(&session, std::fs::Permissions::from_mode(0o664)).unwrap();
        for folder in [&world.projects, session.parent().unwrap()] {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let metadata = std::fs::metadata(&session).unwrap();
        let shared_by = |shared: &'static [&'static str]| {
            folders::Looks::of(Box::new(System {
                user: metadata.uid(),
                gid: metadata.gid(),
                shared,
            }))
        };
        let looks = shared_by(&["dana", "eli"]);
        world.importer.tick_by(&mut world.kept, &looks);
        assert_eq!(
            world.importer.memory.marked,
            BTreeSet::from([identity(&session)])
        );
        older(&mut world, Some(u128::MAX), |_| ());
        for _ in 0..2 {
            world
                .importer
                .tick_by(&mut world.kept, &shared_by(&["dana"]));
        }
        assert_eq!(world.lines(), b"");
        append(&session, &n(&session, 3));
        world
            .importer
            .tick_by(&mut world.kept, &shared_by(&["dana"]));
        assert_eq!(world.lines(), n(&session, 3));
    }

    /// A mark that this build sets on a file that an older one had marked is its own, and is doubted
    /// no more: what the file holds is passed over once it passes, though it did not change since
    /// before the first folder was listed. A refusal of the file itself sets it, of one that an older
    /// build marked and of one that it read on from its end alone, and so does one of the folder over
    /// them.
    #[test]
    fn a_refusal_that_this_build_sees_is_not_doubted() {
        for (at, folder, passes) in [(0, false, 1), (2, false, 0), (0, true, 4)] {
            let (mut world, paths, _) = left_at_the_limit("import-older-refused");
            world.importer.first_listed = Some(u128::MAX);
            let refused = if folder {
                paths[at].parent().unwrap()
            } else {
                &paths[at]
            };
            world.grants.grant(refused);
            world.tick();
            world.grants.take(refused);
            let (_, back, said) = world.tick();
            assert_eq!(back, passes, "{said:?}");
            let lines = world.lines();
            let of = |path: &Path| {
                let mut lines = lines.split_inclusive(|&byte| byte == b'\n');
                lines.any(|line| (1..=4).any(|k| line == n(path, k)))
            };
            assert!(!of(&paths[at]), "{at} {folder}");
            assert_eq!(paths.iter().any(|path| of(path)), cfg!(unix) && !folder);
            for _ in 0..2 {
                assert_eq!(world.tick(), (0, 0, Vec::new()), "{at} {folder}");
            }
            assert_eq!(world.lines(), lines, "{at} {folder}");
        }
    }

    /// A judgement that turns while the healing looks at a transcript whose rest an older build passed
    /// over, or while the tick reads it after, marks it at once: nothing of it that was not handed on
    /// before the refusal is handed on after it. Each judgement of its handles refuses in turn. Where
    /// the memory cannot be written, the tick ends before its reads and the healing alone sees the
    /// refusal: what is written before the next look is passed over as well.
    #[test]
    fn a_judgement_that_turns_while_an_older_mark_is_looked_at_marks() {
        struct Once<'a> {
            path: &'a Path,
            at: u32,
            asked: Cell<u32>,
        }
        impl Judge for Once<'_> {
            fn way(&self, _folder: &Path) -> io::Result<()> {
                Ok(())
            }

            fn accounts_changed(&self) -> Option<u128> {
                Some(0)
            }

            fn judge(&self, _handle: &Handle, path: &Path, what: What) -> io::Result<()> {
                if path == self.path && matches!(what, What::Read | What::After) {
                    let asked = self.asked.replace(self.asked.get() + 1);
                    if asked == self.at {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "refused once",
                        ));
                    }
                }
                Ok(())
            }
        }
        for unwritten in [false, true] {
            let mut at = 0;
            loop {
                let (mut world, paths, _) = left_at_the_limit("import-older-turns");
                let of = |world: &World| {
                    let lines = world.lines();
                    let lines = lines.split_inclusive(|&byte| byte == b'\n');
                    lines
                        .filter(|line| (1..=5).any(|k| *line == n(&paths[2], k)))
                        .count()
                };
                let judge = Once {
                    path: &paths[2],
                    at,
                    asked: Cell::new(0),
                };
                let beside = unwritten.then(|| unwritable(&world));
                world.importer.tick_by(&mut world.kept, &judge);
                let handed = of(&world);
                if let Some(beside) = beside {
                    assert_eq!(handed, 0, "{at}");
                    std::fs::remove_dir(beside).unwrap();
                }
                let refused = judge.asked.get() > at;
                if refused && unwritten {
                    append(&paths[2], &n(&paths[2], 5));
                }
                for _ in 0..2 {
                    world.tick();
                }
                if !refused {
                    assert_eq!(of(&world), if cfg!(unix) { 2 } else { 0 });
                    break;
                }
                assert_eq!(of(&world), handed, "{at}, unwritten: {unwritten}");
                at += 1;
            }
            let least = if cfg!(unix) && !unwritten { 4 } else { 0 };
            assert!(at > least, "{at} judgements");
        }
    }

    /// A file that an older build passed over and that was moved since into a folder which the first
    /// look of this build refuses takes the mark of that folder once the folder passes, and is
    /// doubted no more: what it holds is passed over, and nothing says that it is read on.
    #[test]
    fn a_file_moved_into_a_refused_folder_is_not_doubted() {
        let (mut world, paths, _) = left_at_the_limit("import-older-moved");
        world.importer.first_listed = Some(u128::MAX);
        let folder = world.projects.join("moved");
        std::fs::create_dir(&folder).unwrap();
        std::fs::rename(&paths[2], folder.join(paths[2].file_name().unwrap())).unwrap();
        world.grants.grant(&folder);
        world.tick();
        world.grants.take(&folder);
        for _ in 0..3 {
            let said = world.tick().2;
            assert!(
                !said.iter().any(|line| line.contains("read on")),
                "{said:?}"
            );
        }
        let lines = world.lines();
        let mut lines = lines.split_inclusive(|&byte| byte == b'\n');
        assert!(!lines.any(|line| (1..=3).any(|k| line == n(&paths[2], k))));
    }

    /// A folder of another account that is refused marks the sessions whose files lie under it, and
    /// no other thing keeps that mark: they are doubted no more, and once the folder passes, each is
    /// read on from its end.
    #[test]
    fn a_session_under_a_refused_folder_of_another_account_is_not_doubted() {
        let (mut world, paths, _) = left_at_the_limit("import-older-theirs");
        world.importer.first_listed = Some(u128::MAX);
        let folder = paths[1].parent().unwrap();
        world.grants.theirs.borrow_mut().insert(folder.to_owned());
        world.grants.grant(folder);
        world.tick();
        world.grants.take(folder);
        for _ in 0..3 {
            world.tick();
        }
        let lines = world.lines();
        for path in [&paths[1], &paths[2], &paths[4]] {
            let mut lines = lines.split_inclusive(|&byte| byte == b'\n');
            assert!(!lines.any(|line| (1..=4).any(|k| line == n(path, k))));
        }
    }

    /// The file that a session leaves for another is marked by this build and doubted no more,
    /// though an older build had marked it: where it takes its session back, it is read on from its
    /// end, though it holds a line more than the copy that held the session meanwhile.
    #[test]
    fn a_doubted_file_that_its_session_leaves_is_not_doubted() {
        let (mut world, paths, _) = left_at_the_limit("import-older-left");
        world.importer.first_listed = Some(u128::MAX);
        let session = &paths[1];
        let aside = world.home.folder().join("aside");
        std::fs::rename(session, &aside).unwrap();
        let copy = world
            .projects
            .join("a-copy")
            .join(session.file_name().unwrap());
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(&copy, [n(session, 1), n(session, 2)].concat()).unwrap();
        world.tick();
        std::fs::rename(&aside, session).unwrap();
        std::fs::remove_file(&copy).unwrap();
        for _ in 0..3 {
            world.tick();
        }
        append(session, &n(session, 5));
        world.tick();
        let lines = world.lines();
        let taken: Vec<u32> = (1..=5)
            .filter(|&k| {
                let mut lines = lines.split_inclusive(|&byte| byte == b'\n');
                lines.any(|line| line == n(session, k))
            })
            .collect();
        assert_eq!(taken, [5]);
    }

    /// The place after the lines that were handed on, and the lines after it: a line longer than
    /// the follower hands on is not one of them, and where the file holds fewer there is none.
    #[test]
    fn the_place_after_the_lines_handed_on() {
        struct Held(&'static [u8]);
        impl Files for Held {
            fn length(&self, _path: &Path) -> io::Result<Option<u64>> {
                Ok(u64::try_from(self.0.len()).ok())
            }

            fn read_at(&self, _path: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
                let from = usize::try_from(from).map_err(io::Error::other)?;
                let rest = self.0.get(from..).unwrap_or_default();
                // A part ends anywhere in a line.
                Ok(rest[..rest.len().min(most).min(3)].to_vec())
            }
        }
        let held = Held(b"aa\nlonger\nbb\n\ncc\n");
        let of =
            |lines: u64, longest: u64| after_lines(&held, Path::new("one"), lines, 17, longest);
        assert_eq!(of(0, 7), Some((0, 5)));
        assert_eq!(of(1, 7), Some((3, 4)));
        assert_eq!(of(2, 7), Some((10, 3)));
        assert_eq!(of(2, 6), Some((13, 2)));
        assert_eq!(of(4, 6), Some((17, 0)));
        assert_eq!(of(5, 7), Some((17, 0)));
        assert_eq!(of(5, 6), None);
        assert_eq!(after_lines(&held, Path::new("one"), 1, 18, 7), None);
    }

    /// Where the system gives no time of a birth or of a write, or a birth that is later than what the
    /// home wrote says, the home does not tell when its first folder was listed; and in such a home no
    /// mark of an older build goes: nothing that a mark hides is handed on, and a later line of each
    /// transcript is.
    #[test]
    fn no_mark_goes_where_the_home_does_not_tell_when_its_first_folder_was_listed() {
        use super::super::handle::trusted;
        let times = [Some(20), Some(10), Some(10), Some(20)];
        let told = |[first, home, ids, list]: [Option<u128>; 4]| trusted(first, home, ids, list);
        assert_eq!(told(times), Some(20));
        for at in 0..times.len() {
            let mut unread = times;
            unread[at] = None;
            assert_eq!(told(unread), None, "the time {at} does not read");
        }
        assert_eq!(told([Some(20), Some(11), Some(10), Some(20)]), None);
        assert_eq!(told([Some(21), Some(10), Some(10), Some(20)]), None);

        // The home tells the time in the second case, and its transcripts lie on another volume.
        for listed in [None, Some(u128::MAX)] {
            let (mut world, paths, _) = left_at_the_limit("import-older-untold");
            starts(&mut world, listed);
            if listed.is_some() {
                world.importer.volume = world.importer.volume.map(|volume| volume ^ 1);
            }
            for _ in 0..3 {
                world.tick();
            }
            assert_eq!(world.lines(), b"", "{listed:?}");
            for path in &paths {
                append(path, &n(path, 5));
            }
            world.tick();
            let (taken, held) = taken_and_held(&world, &paths, &[5]);
            assert_eq!(taken, held, "{listed:?}");
        }
    }

    /// Writes the ids of the home at `home` as they were drawn `earlier` milliseconds before the
    /// home was born, and gives the time: 1970 where the system does not tell the birth.
    fn draws(home: &Path, earlier: i64) -> Timestamp {
        let born = std::fs::metadata(home).unwrap().created().ok();
        let born = born.and_then(|born| born.duration_since(std::time::UNIX_EPOCH).ok());
        let millis = born.map_or(0, |born| i64::try_from(born.as_millis()).unwrap() - earlier);
        let at = Timestamp::from_unix_millis(millis).unwrap();
        let ids = hive_store::ingest::Home {
            node: NodeId::new(at, [7; RANDOM_BYTES]),
            person: PersonId::new(at, [8; RANDOM_BYTES]),
            unfiled: ProjectId::new(at, [9; RANDOM_BYTES]),
        };
        ids::write_ids(home, &ids).unwrap();
        at
    }

    /// A home that was copied, with the times of its files and without, tells no time of its first
    /// listing and lets no mark of an older build go, though the mark is on a transcript that was
    /// mended since and did not change since the copy was made: the ids of the home are older than
    /// its folder. The home that was copied tells it.
    #[cfg(unix)]
    #[test]
    fn a_home_that_was_copied_lets_no_mark_go() {
        for how in ["-R", "-Rp"] {
            let mut world = World::new("import-older-copied", &[]);
            let drawn = draws(world.home.folder(), 0);
            let session = many(&world.projects, 0..1, &[1, 2]).remove(0);
            older(&mut world, None, |memory| {
                memory.marked = BTreeSet::from([identity(&session)]);
            });
            let place = Home::new("import-older-copy").unwrap();
            let born = |home: &Path| std::fs::metadata(home).unwrap().created().ok();
            // A copy in the millisecond in which the ids were drawn is told apart by nothing.
            let copy = in_the_next(place.folder(), drawn, |copy| {
                let copied = std::process::Command::new("cp")
                    .arg(how)
                    .args([world.home.folder(), copy])
                    .status()
                    .unwrap();
                assert!(copied.success());
            });
            let start = |home: &Path, kept: &mut Logged| {
                Importer::start(home, "claude-code", no_resume, kept).unwrap()
            };
            let mut kept = Logged::default();
            let told = start(world.home.folder(), &mut kept).first_listed;
            assert_eq!(told.is_some(), born(world.home.folder()).is_some(), "{how}");
            let mut importer = start(&copy, &mut kept);
            assert_eq!(importer.first_listed, None, "{how}");
            assert_eq!(
                importer.memory.doubted,
                BTreeSet::from([identity(&session)])
            );
            for _ in 0..2 {
                importer.tick_by(&mut kept, &world.grants);
            }
            assert_eq!(kept.lines, Vec::<Vec<u8>>::new(), "{how}");
        }
    }

    /// The folder in `place` that `make` makes, made again until it was born after the millisecond of
    /// `at`, where the system tells its birth.
    #[cfg(unix)]
    fn in_the_next(place: &Path, at: Timestamp, make: impl Fn(&Path)) -> PathBuf {
        for turn in 0_u32.. {
            let folder = place.join(turn.to_string());
            make(&folder);
            let Ok(born) = std::fs::metadata(&folder).unwrap().created() else {
                return folder;
            };
            let born = born.duration_since(std::time::UNIX_EPOCH).unwrap();
            if i64::try_from(born.as_millis()).unwrap() > at.unix_millis() {
                return folder;
            }
        }
        unreachable!("a later millisecond comes")
    }

    /// A transcript that was there before the first folder was listed is older than the time that the
    /// home gives for it, though the home was made and started before the transcript was written; and
    /// one written after is not. A home whose ids were drawn before its folder was born, or whose list
    /// is older than the folder of the list, was put there with them, and tells no time.
    #[test]
    fn a_home_says_when_its_first_folder_was_listed() {
        use super::super::handle::first_listed;
        let before = Home::new("import-listed-before").unwrap();
        let old = (before.folder()).join("10000000-0000-4000-8000-000000000001.jsonl");
        let (home, drawn, list) = loop {
            let home = Home::new("import-listed").unwrap();
            let list = folders::list_file(home.folder(), "claude-code");
            let drawn = draws(home.folder(), 0);
            std::fs::write(&old, n(&old, 1)).unwrap();
            assert_eq!(first_listed(home.folder(), Some(drawn), &list), None);
            assert!(folders::add(home.folder(), "claude-code", before.folder()).unwrap());
            let Some(first) = first_listed(home.folder(), Some(drawn), &list) else {
                return assert!(
                    std::fs::metadata(home.folder()).unwrap().created().is_err(),
                    "the system tells the time and it is not taken"
                );
            };
            // Both within one tick of the clock of the file system say nothing: again.
            if changed(&old).is_none_or(|changed| changed < first) {
                break (home, drawn, list);
            }
        };
        let first = first_listed(home.folder(), Some(drawn), &list);
        append(&old, &n(&old, 2));
        assert!(changed(&old).is_none_or(|changed| Some(changed) >= first));
        assert!(folders::add(home.folder(), "claude-code", home.folder()).unwrap());
        assert_eq!(
            first_listed(home.folder(), Some(drawn), &list),
            first,
            "a second folder"
        );
        let earlier = Timestamp::from_unix_millis(drawn.unix_millis() - 1).unwrap();
        assert_eq!(first_listed(home.folder(), Some(earlier), &list), None);
        assert_eq!(first_listed(home.folder(), None, &list), None);
        let opened = std::fs::OpenOptions::new().write(true).open(&list).unwrap();
        opened
            .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
            .unwrap();
        assert_eq!(first_listed(home.folder(), Some(drawn), &list), None);
    }

    /// One step of a drawn order.
    #[derive(Clone, Debug)]
    enum Step {
        /// A tick in which the system gives every open, or gives as many as the number and refuses
        /// the next one by the way of [`REFUSALS`] of this place.
        Tick(Option<(usize, u64)>),
        /// A tick in which the store takes this many parts, and no more.
        Short(usize),
        /// A line written into one of the transcripts.
        Write(usize),
        /// A new transcript.
        New,
        /// A transcript moved into another folder.
        Move(usize),
        /// A stop and a start.
        Restart,
        /// A daemon that is killed at its first part, and a start.
        Kill,
    }

    /// In every drawn order of ticks that meet the limit of open files at any open, of ticks that
    /// the store stops, of writes, new transcripts, moves, stops and kills, each line of each
    /// transcript is handed on, in the order of its file, and nothing is marked. No line is handed
    /// on twice, but after a kill, whose lines the store holds once by their ids.
    #[test]
    fn every_drawn_order_with_a_want_of_open_files_hands_on_each_line_once() {
        use proptest::prelude::*;
        let step = prop_oneof![
            6 => (0..REFUSALS.len(), 0_u64..80).prop_map(|wants| Step::Tick(Some(wants))),
            1 => Just(Step::Tick(None)),
            1 => (0_usize..4).prop_map(Step::Short),
            4 => (0_usize..8).prop_map(Step::Write),
            2 => Just(Step::New),
            1 => (0_usize..8).prop_map(Step::Move),
            1 => Just(Step::Restart),
            1 => Just(Step::Kill),
        ];
        let config = proptest::test_runner::Config {
            cases: 96,
            ..hive_core::strategy::config()
        };
        let mut runner = proptest::test_runner::TestRunner::new(config);
        let ran = runner.run(&proptest::collection::vec(step, 1..24), |steps| {
            let killed = steps.iter().any(|step| matches!(step, Step::Kill));
            let mut world = World::new("import-drawn", &[]);
            // Each transcript, where it lies, by its first path, and the lines that it holds.
            let mut held: Vec<(PathBuf, PathBuf, u32)> = Vec::new();
            for step in steps {
                match step {
                    Step::Tick(None) => drop(world.tick()),
                    Step::Tick(Some((mode, opens))) => {
                        REFUSALS[mode](opens, &mut || drop(world.tick()));
                    }
                    Step::Short(parts) => {
                        world.kept.stops_after = Some(world.kept.lines.len() + parts);
                        world.tick();
                        world.kept.stops_after = None;
                    }
                    Step::New => {
                        let session = u32::try_from(held.len()).unwrap();
                        let path = many(&world.projects, session..session + 1, &[1]).remove(0);
                        held.push((path.clone(), path, 1));
                    }
                    Step::Restart => world.restart(),
                    Step::Kill => drop(world.killed()),
                    Step::Write(at) | Step::Move(at) if held.is_empty() => {
                        let _ = at;
                    }
                    Step::Write(at) => {
                        let at = at % held.len();
                        let (_, path, lines) = &mut held[at];
                        *lines += 1;
                        append(path, &n(path, *lines));
                    }
                    Step::Move(at) => {
                        let at = at % held.len();
                        let (_, path, lines) = &mut held[at];
                        let folder = world.projects.join(format!("m-{lines}"));
                        std::fs::create_dir_all(&folder).unwrap();
                        let to = folder.join(path.file_name().unwrap());
                        std::fs::rename(&*path, &to).unwrap();
                        *path = to;
                    }
                }
                prop_assert_eq!(marked(&world), 0);
            }
            for _ in 0..2 {
                world.tick();
            }
            let taken = world.lines();
            for (_, path, lines) in &held {
                // The fields that name the session, with which each of its lines begins.
                let own = line(path, "");
                let session = own.strip_suffix(b"}\n").unwrap();
                let mut of: Vec<&[u8]> = Vec::new();
                for line in taken.split_inclusive(|&byte| byte == b'\n') {
                    if line.starts_with(session) && !(killed && of.contains(&line)) {
                        of.push(line);
                    }
                }
                let ks: Vec<u32> = (1..=*lines).collect();
                prop_assert_eq!(of.concat(), lines_of(path, &ks));
            }
            Ok(())
        });
        if let Err(error) = ran {
            panic!("{error}");
        }
    }
}
