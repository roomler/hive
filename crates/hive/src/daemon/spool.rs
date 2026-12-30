//! The spool of the hooks: what the shim keeps where it found no daemon, or one that was busy, and
//! what the daemon takes from it at its start and after.
//!
//! # The appended file
//!
//! The shim (block B12) keeps each hook that it could not hand over as one frame at the end of one
//! file of its harness, `<home>/spool/<harness>/open.log`, readable by its owner alone, which every
//! writer appends to ([`keep`]). A frame is written by one call of `write`: a fixed mark of eight
//! bytes ([`MARK`]), the length of what follows up to the check, the stamp of the hook as its text
//! with the length of that text, a byte of flags, the fields that its flags name, the body of the
//! hook as the harness gave it, and a CRC-32C of all of it before the check. The mark and the check
//! let a reader find the next frame after a torn one. A frame whose flags hold a bit that this
//! build does not know ([`KNOWN_FLAGS`]) is refused for what it holds: it is set aside, and never
//! handed.
//!
//! Each bit of the flags that this build knows names a field, and the fields stand after the flags
//! in the order of their bits, each as the length of its text in one byte and that text, in UTF-8,
//! of one byte at least and [`FIELD_MOST`] at most ([`Note`]). [`CLOSED`] names the rule that
//! closed the point of the hook: no daemon answered the shim in time, and it answered the harness
//! as that rule fails closed. The job of the hub records that decision as the shim's once a pass
//! hands it the hook (`hub.rs`, The rules). [`STATED`] names the version of the harness that the
//! hook stated. [`WAITED`] says how long the shim waited for the daemon before it answered, in
//! whole milliseconds, as a decimal number without a sign or a leading zero. [`LET_GO`] names the
//! rule that closed the point where the shim let the harness go on all the same, since the harness
//! had been refused that end before, and the job records that as well. [`PROCESS`] names the process
//! of the harness that ran the hook, by its id and by the time at which the system made it, or says
//! that the harness named none ([`Named`]). On Linux, where that time counts from the start of the system, it
//! names the boot as well, as a process of a later boot may have the id and the time of one before it. The shim
//! leaves the process out where the system does not tell it all of these, and the frames of earlier builds do
//! not hold it. The daemon believes it as little as the
//! header of a hook that it takes itself: it asks the system whether that process runs, whether it was
//! made then and whether it can be a harness (`watch.rs`). A frame without any of
//! them holds no field, and its flags are [`NO_FLAGS`], as the frames of earlier builds are. A
//! field holds no control character: the mark holds three (`\r`, `\n` and `\x1a`), so no field can
//! hold a mark, and a frame cut short after a field never reads as a frame hidden in that field
//! (the review of #583, F1). A frame whose field does not read, as one that runs past the frame,
//! one that is empty, one that is no UTF-8 and one that holds a control character, is refused for
//! what it holds as well. The stamp draws the ids of a hook taken from the spool as it would have
//! drawn them when it ran (`stamp.rs`), and names its input, which the daemon takes once
//! (`taken.rs`).
//!
//! A writer opens the file to read and to append, and creates it for its user alone where it is not
//! there. It takes the shared lock of the file ([`locked`]), and checks that its handle is still
//! the file of that name: where the drain renamed the file in between, it lets go and opens the new
//! one. It does not wait for the lock: the drain takes the exclusive lock of a file only once it
//! renamed it, so a writer that finds it held opens the new file at once. It writes its frame in
//! one call, and lets go of the lock before it closes the file. A writer that finds the file held by
//! another program now, so that its open would wait for that program (an oplock on Windows, a
//! lease on Linux) or fail (a handle without the share of writing on Windows), neither waits nor
//! drops its hook: it writes its frame into a segment of its own, created new for its owner alone
//! under the name `<its stamp>.seg.new`, which no pass reads while a writer holds its lock, and
//! renames it to `<its stamp>.seg` once the frame is whole, so that no pass takes the segment
//! before its frame is in it. It holds the shared lock of that file from its create until it
//! closes it, and renames it through its handle before it lets go of the lock, so that a program
//! that scans a file on its close finds a segment, and a pass that finds the segment before the
//! writer lets go leaves it to the next pass. On Windows the handle
//! holds the right of deletion from the create on, so that another program that opens the file
//! without the share of deletion is refused, rather than refuse the rename. A rename that the
//! system refuses still is tried again, a thousand times with a yield between, as the lock of a
//! segment is; the writer then removes the file, and its error says so. A writer checks, once it
//! holds its lock, that its handle is still the file of its name, and makes a new file where it
//! is not: a pass takes a file under its name of writing whose lock no writer holds, as one that a
//! writer that stopped between its create and its rename left, renames it to a segment of the
//! drain, and takes its frame, or counts as torn what the writer cut short. A file
//! that is not the user's own alone is refused as it is (`home.rs`, The appended file). A writer
//! syncs nothing: a crash of the shim or of the daemon loses nothing that `write` took, and a loss
//! of power may lose the last seconds that the system had not written yet, which come back as a
//! torn or a short tail. A writer that finds the file at [`RENAME_AT`] or past it renames it to
//! `<its stamp>.seg` before it writes, or to `<its stamp>-<n>.seg` where a segment has that name,
//! so that a program that scans a file on its close reads a bounded file.
//!
//! The lock is the lock of one byte far past any end of the file, and not of the whole file
//! ([`locked`]): on Windows a lock of the whole file is refused on a handle opened to append alone,
//! and refuses every write under it, the locking handle's own too. On the other systems it is the
//! lock of `flock`, which refuses no write.
//!
//! Every handle through which the spool takes a lock is a [`Handle`], which lets go of its lock
//! before it closes the file, however its use ends: a return, an error or a panic. On the systems
//! other than Windows the lock of `flock` belongs to the open file and not to the handle, and a
//! child process that another thread starts holds a copy of every handle of its parent from its
//! fork to its exec. A lock that went only with the close would so outlive the spool's use of the
//! file by that instant, and a pass in it would find a file that a writer, a pass or a handing had
//! closed still held, and leave it to a later pass. The shim starts no child, but the daemon
//! starts the sessions that it launches (block B32), while its drain runs. A lock let go is let go
//! for every copy of the handle. On Windows a child inherits no handle of the spool, and the system
//! lets go of the locks of a handle that closes, but in a time that depends on its resources, as
//! the documentation of `LockFileEx` says, so the handle lets go of its lock there as well.
//!
//! # The drain
//!
//! The daemon drains the spool on a thread of its own once it serves, and again on a tick for as
//! long as it serves ([`drain`] is one pass), in the order of the stamps, so that new hooks are not
//! held behind old ones: the ingest takes events whatever the order in which they come. The daemon
//! hands the hooks of a pass to its keeper in batches, and waits for their outcomes once a batch is
//! handed ([`drain_batched`]), so that the keeper commits a batch together; a hook whose outcome is
//! an error stays, or is set aside, as it would alone, whatever became of the hooks beside it. A
//! pass renames `open.log` of each harness to a segment, `d<n>.seg`, so that the writers after it
//! open a new file, but where it holds nothing yet, as when a writer has just made it. The number
//! of a segment of the drain only grows in a process, so that a pass or a handing that read a
//! segment never reads or removes by its name a later file of that name. It takes the exclusive
//! lock of each segment, which writers that opened it before the rename and are inside their write
//! hold off. It asks for the lock without waiting, and asks again for a while, since a writer holds
//! its lock for one call of `write` (`LOCK_TRIES`); where writers still hold it, the pass leaves
//! the segment for the next pass, so that a writer that stopped inside its write holds no pass. A
//! writer that opened it before the rename and takes its lock after the drain's fails its check and
//! writes to the new file, so no byte is written into a segment once its reader had its lock. The
//! pass reads each segment whole: a whole frame is a hook; one whose check fails, and one cut short
//! at the end, is torn, and the reader looks for the next mark. A rename that the system refuses
//! for now, as while a program that scans files holds the file without the share of deletion,
//! leaves the file for the next pass. A folder that the system does not let the daemon enter, as one
//! that another user owns, is left whole in the same way, and the pass goes on to the others.
//!
//! A hook is taken through the keeper as a posted hook is, and nothing of a batch is settled before
//! the store is synced through its takes (`listen.rs`, The serving). Once the pass took every
//! hook of a segment, it sets the hooks refused for what they hold aside into
//! `<home>/spool/<harness>/unread/`, counts the torn bytes, which nothing keeps, and removes the
//! segment. A hook is set aside once each value in it is masked, as
//! `masked-<the text of its stamp>.hook`, and under `<stem>-<n>.<ending>` where a file of the folder
//! has that name, so that nothing set aside takes the place of what was set aside before. What is set
//! aside is said once and goes after a week ([`aside`]), and it is never taken again but in one case,
//! below. Where the pass left
//! hooks of a segment, as a keeper that is busy leaves them, or one that another hands now, or one
//! that is refused while nothing can search it, it first writes them into a new segment, synced, and
//! removes the old one then. A daemon that ends before the removal finds the segment again at its
//! next start, and the record of the hooks taken keeps each hook from being taken twice
//! (`taken.rs`).
//!
//! A daemon of an earlier build sets the frame of a later shim aside where its flags hold a bit that
//! this daemon does not know, as after an update of the program while the daemon still runs, or after
//! a step back to an earlier build. So a daemon puts back into the spool, once at its start, each frame
//! that lies aside under the name of a hook with a bit that the first builds did not know
//! ([`FIRST_FLAGS`]) and that it reads itself ([`aside::put_back`]), and its first pass takes them in the
//! order of their stamps with the others. A frame that it reads and that its keeper refuses for what it
//! holds lies aside under another ending ([`REFUSED`]), so that no start takes it again.
//!
//! The drain reads the files of the form of earlier builds as well: one file for each hook, under
//! the name `<the text of its stamp>.hook`, which it removes once its hook is taken. A file of the
//! folder whose name is neither does not read, and is moved aside. A read that the system refuses
//! for now, as it does while a program that scans files holds a new file for an instant, leaves the
//! file in place for the next pass, says it in what the pass did ([`Drained::left`]), and the pass
//! goes on. A pass removes the count that earlier builds kept beside the folder of a harness once
//! the folder holds no file of their form.
//!
//! The file of a hook, [`Spooled::file`], is the name that the hook has in the spool: its file in
//! the form of earlier builds, and the name `<the text of its stamp>.hook` that it would have there
//! for a hook of a segment, which [`keep`] gives as well. Two hooks of the spool never share it.
//!
//! A take that refuses the hook for what it holds (an error of the kind `InvalidData`) sets it
//! aside as one that does not read. A take that says that the hook is handed now by another
//! ([`flying`]) leaves it to that one, and the pass goes on. Any other error of a take ends the pass
//! with the hook in place, as a keeper that is busy or stopping gives one: the next pass takes it.
//! A pass that ends so gives what it did up to its end with its error ([`Cut`]), the files that it
//! left among it. What a take holds beside what became of its hook, as the daemon holds its file
//! in flight, is let go once the hook is settled ([`drain_holding`]).
//!
//! # Before a hook that ends a turn or a session
//!
//! The closings that the adapter of Claude Code makes at the end of a turn read what Hive took of
//! the turn before (`hive_adapter::Known::standing`), and the end of a call that waited in the
//! spool would come after them. So before the hub takes the hook of a point that ends a turn or a
//! session, the daemon renames `open.log` as a pass does, and hands the hooks of the spool of its
//! session whose stamps are not later than its stamp to the keeper ahead of it, in the order of
//! their stamps ([`hand_until`], from the handler of `listen.rs`, The serving). The same holds
//! before a start that takes up a session again, a resume or a compaction, since the first take of
//! the start of a session writes what stands of it: the start of its first process, which waited
//! in the spool, comes before the resume. A hook of the spool with a later stamp was fired after
//! that point, and a hook of another session need not come before it: both wait for the next pass.
//! The one that hands ([`Handing`]) is asked before each
//! read whether to read a hook at all, so that a hook that it knows to be of another session is
//! never read, and again after a read that the system refused now, whether to read it again. It
//! is asked as well before the lock of each segment, and again each time that writers held that
//! lock through the asks of the drain, whether to go on: so the reads stop at the budget of the
//! hook, and a writer that stopped inside its write holds the handing no longer than that budget.
//! Where it does not go on, the handing ends before it hands any hook, and the hook that ends the
//! turn waits behind them for a pass. Or it passes over the segment or the folder, where no hook in
//! it has to come before ([`Handing::segment`]). The files that do not read by their names are left to the
//! passes of the drain.
//!
//! The handing never takes a hook that it could not read for one that is not there, since a hook
//! of the spool moves while it is read: a pass or a writer renames `open.log`, and a pass or a
//! handing writes a segment again under a new name. A rename of `open.log`, and a lock or a read of
//! a segment, that the system refused now ask the one that hands again, as writers that held a
//! lock do, and end the handing at its budget. A file that the listing of a folder named and that
//! is gone at its lock or its read moved to a name that the listing did not hold, or left the
//! spool, so the folder is listed again, a bounded number of times (`LISTINGS_MOST`), and the
//! handing ends where its files still move. A hook gone from its place that the spool still holds
//! ([`there`]) ends the handing as well. [`waiting`] lists a folder again as the handing does.
//!
//! A listing that a rename runs beside may name the file under neither of its names on Windows,
//! and listing again finds no file that no listing named. So a scan lists the folder of a harness
//! under the lock of the renames and the settlings of this process (`SEGMENTS`), which every
//! rename of the drain, the handing and the salvage holds. That lock is of one process. One rename
//! of hooks already kept stays outside it: a writer that renames `open.log` at [`RENAME_AT`], in
//! the process of a shim, once for each [`RENAME_AT`] bytes that its harness spools; a scan that
//! lists the folder of that harness at that moment may pass over the hooks of that `open.log` on
//! Windows. For [`waiting`] that is a delay, and loses nothing: the daemon reads the spool so only
//! to learn the sessions of its hooks (`listen.rs`) and to forget the hooks taken (`taken.rs`), and
//! neither needs a hook of `open.log`, from which no hook is taken; the next reading finds them. A
//! handing ahead of an end renamed `open.log` before it lists, so that a file renamed then holds
//! [`RENAME_AT`] bytes of hooks spooled since. A process other than the daemon that read the spool
//! while the daemon drains it would list beside the renames of the daemon in the same way, so the
//! tests of the daemon ask it through its API, and read the spool once it stopped.
//!
//! The answer to that hook waits for what must come before it, and not for the spool: the jobs of
//! the hooks handed and its own are kept in the order in which they were handed, and may share one
//! commit, and the hooks are settled once the hook is answered ([`Handed::settle`]): a segment
//! goes, written again without the hooks taken where it holds others. A daemon that ends between
//! the answer and the settling finds the hooks again at its next start, and the record of the hooks
//! taken keeps each from being taken twice (`taken.rs`). A pass and a handing that settle one
//! segment at one moment may each write again a hook that the other took, which is then taken a
//! second time, and writes nothing; neither ever drops a hook that it did not take.
//!
//! # Before a read
//!
//! A hook that its shim kept here was fired before any read of the API that comes after the keep,
//! and the views that answer the read hold it. So before the hub serves a read, the daemon hands
//! every hook of the spool, of every harness and session, to the keeper ahead of it through
//! [`hand_until`], as before a hook that ends a turn, and the read waits for their jobs (the
//! handler of `listen.rs`, The serving).
//!
//! # The bound
//!
//! The spool of one harness holds at most the bytes of a [`Bound`]; the shim passes [`BOUND`]. A
//! hook has 50 ms in all, so [`keep`] writes no count: it reads the size of `open.log` from its
//! handle, and lists the folder only where the file is new, as after each pass of the drain, where it
//! renames it at [`RENAME_AT`], and where it keeps its frame apart. So what the passes leave in the
//! spool counts, as hooks that nothing can search. Where the files of the harness then hold the bytes
//! of the bound, it writes nothing and answers [`Kept::Full`], which the caller tells from an error of the file system; so
//! does an input larger than the bound. The shim then drops the input and counts it. The spool may
//! so pass the bound by what one `open.log` holds: the bound is a guard and no account.

use core::fmt;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hive_core::time::Duration;
use uuid::Uuid;

use super::home::{
    append_own, create_own_to_rename, make_own_folder, open_own, read_own, write_own,
};
use super::sources::Process;
use super::stamp::Stamp;

pub mod aside;

use aside::Asides;

/// The folder of the spool in the home.
pub const SPOOL: &str = "spool";

/// The ending of a file of one hook, of the form of earlier builds, and of the name of a hook of a
/// segment ([`Spooled::file`]).
pub const ENDING: &str = "hook";

/// The file of a harness that every writer appends to.
pub const OPEN: &str = "open.log";

/// The ending of a segment: a file of frames that a writer or the drain renamed.
pub const SEGMENT: &str = "seg";

/// The folder of the files and the bytes that do not read, in a harness's folder.
pub const UNREAD: &str = "unread";

/// The ending of torn bytes that earlier builds set aside.
const TORN: &str = "torn";

/// The ending of the count of a harness beside its folder, `<home>/spool/<harness>.count`: what went
/// from the folder of the unread ([`aside::Gone`]). Earlier builds kept the count of the spool under
/// it, which a pass removes once the folder holds no file of the form of earlier builds: a shim of an
/// earlier build makes it again from the files where it is missing.
const COUNT: &str = "count";

/// The ending of the name under which a frame lies aside that this build reads and whose hook the
/// keeper refused for what it holds, where an earlier build would have set it aside for a bit of its
/// flags: no start takes it again ([`aside::put_back`]).
const REFUSED: &str = "refused";

/// The size of `open.log` at which a writer renames it to a segment before it writes.
pub const RENAME_AT: u64 = 1024 * 1024;

/// The mark that begins each frame.
pub const MARK: [u8; 8] = *b"\xd7hive\r\n\x1a";

/// The flags of a frame that says nothing more.
pub const NO_FLAGS: u8 = 0;

/// The bit of the flags of a frame that holds the name of the rule that closed the point of its
/// hook while the shim reached no daemon ([`Note::closed`]).
pub const CLOSED: u8 = 1;

/// The bit of the flags of a frame that holds the version of the harness that its hook stated
/// ([`Note::stated`]).
pub const STATED: u8 = 1 << 1;

/// The bit of the flags of a frame that holds how long the shim waited for the daemon before it
/// answered its hook ([`Note::waited`]).
pub const WAITED: u8 = 1 << 2;

/// The bit of the flags of a frame that holds the name of the rule that closed the point of its
/// hook where the shim let the harness go on all the same ([`Note::let_go`]).
pub const LET_GO: u8 = 1 << 3;

/// The bit of the flags of a frame that says which process of a harness ran its hook, or that the
/// harness named none ([`Note::process`]).
pub const PROCESS: u8 = 1 << 4;

/// The bits of the flags that the builds knew which set a frame aside for good: one that lies aside
/// with another bit may be taken again by a build that knows that bit ([`aside::put_back`]).
const FIRST_FLAGS: u8 = CLOSED | STATED | WAITED | LET_GO;

/// The bits of the flags of a frame that this build knows, those of the first builds ([`FIRST_FLAGS`])
/// and [`PROCESS`]. A frame with any other bit is refused for what it holds ([`read`]): a pass or a handing
/// sets it aside and hands it to no keeper, so that a daemon of this build hands on no frame that a
/// later build wrote with a bit whose meaning it does not know.
pub const KNOWN_FLAGS: u8 = FIRST_FLAGS | PROCESS;

/// The most bytes of the text of a field of a frame.
pub const FIELD_MOST: usize = 255;

/// The most bytes of the fields of a frame: one of each bit that this build knows, of which
/// [`CLOSED`] and [`LET_GO`] never stand together.
const FIELDS_MOST: usize = 4 * (1 + FIELD_MOST);

/// The most bytes of a body that a drain reads: the bound of the input of a hook.
const SPOOLED_MOST: usize = super::hub::HOOK_MOST;

/// The bytes of a frame around its stamp, its fields and its body: the mark, the length, the length
/// of the stamp, the flags and the check.
const FRAMING: usize = MARK.len() + 4 + 1 + 1 + 4;

/// The most bytes of the text of a stamp.
const STAMP_MOST: usize = 255;

/// The most bytes of a frame.
const FRAME_MOST: usize = FRAMING + STAMP_MOST + FIELDS_MOST + SPOOLED_MOST;

/// The most bytes of a segment that a drain reads: the bound of the spool of the shim, and one
/// frame of the largest body past it. A segment holds what `open.log` held at its rename, about
/// [`RENAME_AT`], with the frames of the writers that were inside their write then.
const SEGMENT_MOST: usize = BOUND.bytes as usize + FRAME_MOST;

/// How often a writer opens `open.log` again where the drain or another writer renamed it between
/// its open and its lock: far past what two renames in a row give.
const OPENS: u32 = 16;

/// The offset of the byte whose lock is the lock of a file of the spool on Windows: far past any
/// end of a file ([`locked`]).
#[cfg(windows)]
const FAR: u64 = 1 << 62;

/// The most that the spool of one harness holds: bytes alone, since the appended file counts no
/// hooks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bound {
    /// The most bytes of the files of the harness.
    pub bytes: u64,
}

/// The bound that the shim passes: 256 MiB of one harness.
pub const BOUND: Bound = Bound {
    bytes: 256 * 1024 * 1024,
};

/// The bound that a full spool met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Full {
    /// It holds the most bytes, or the input is larger than the bytes that are left.
    Bytes,
}

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Bytes => "the spool holds its most bytes, or more than the input leaves room for",
        })
    }
}

/// What a keep did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kept {
    /// The input is kept in the spool under this name ([`Spooled::file`]).
    File(PathBuf),
    /// The spool of the harness is full, and nothing is written.
    Full(Full),
}

/// What a hook says of the process of the harness that ran it, as the frame of the spool keeps it
/// ([`PROCESS`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Named {
    /// The harness named no process to its hook.
    None,
    /// It named this one, which the system had made at that time as the hook ran, in this boot of the system
    /// (`launched::keeper::boot`), which Linux alone names.
    One(Process, Option<Uuid>),
}

impl Named {
    /// The text of a hook whose harness named no process.
    const NONE: &'static str = "none";

    /// The text of the field: `none`, or the id of the process and the time at which the system made it
    /// ([`Process::made`]), as two decimal numbers without a sign or a leading zero, with a space between, and
    /// after one more space the boot, where there is one, as the system writes it.
    fn text(self) -> String {
        match self {
            Self::None => Self::NONE.to_owned(),
            Self::One(Process { id, made }, None) => format!("{id} {made}"),
            Self::One(Process { id, made }, Some(boot)) => format!("{id} {made} {boot}"),
        }
    }

    /// What the text of a field says, or nothing where it is not one that [`Named::text`] writes.
    fn read(text: &str) -> Option<Self> {
        if text == Self::NONE {
            return Some(Self::None);
        }
        let mut words = text.split(' ');
        let process = Process {
            id: words.next()?.parse().ok()?,
            made: words.next()?.parse().ok()?,
        };
        let boot = match words.next() {
            Some(boot) => Some(Uuid::parse_str(boot).ok()?),
            None => None,
        };
        let named = Self::One(process, boot);
        (named.text() == text).then_some(named)
    }
}

/// What the frame of a hook says beside its body, in the fields that its flags name (the module
/// doc, The appended file). A hook of a file of the form of earlier builds says nothing.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Note {
    /// The name of the rule that closed the point of the hook, where no daemon answered the shim in
    /// time, so that the shim answered the harness as the rule fails closed ([`CLOSED`]).
    pub closed: Option<String>,
    /// The version of the harness that the hook stated ([`STATED`]).
    pub stated: Option<String>,
    /// How long the shim waited for the daemon before it answered the harness ([`WAITED`]).
    pub waited: Option<Duration>,
    /// The name of the rule that closed the point of the hook, where the shim let the harness go on
    /// all the same: the end of a turn that was refused before ([`LET_GO`]). It stands in place of
    /// [`Note::closed`].
    pub let_go: Option<String>,
    /// The process of the harness that ran the hook, or that the harness named none ([`PROCESS`]).
    /// The frame of an earlier build does not say it, nor does one whose shim got no answer of the
    /// system.
    pub process: Option<Named>,
}

impl Note {
    /// The flags and the fields of a frame of this note.
    ///
    /// # Errors
    ///
    /// A field that is empty, longer than [`FIELD_MOST`] or that holds a control character, as
    /// `InvalidInput`.
    fn framed(&self) -> io::Result<(u8, Vec<u8>)> {
        let mut flags = NO_FLAGS;
        let mut fields = Vec::new();
        let waited = self.waited.map(|waited| waited.as_millis().to_string());
        let process = self.process.map(Named::text);
        for (bit, text) in [
            (CLOSED, &self.closed),
            (STATED, &self.stated),
            (WAITED, &waited),
            (LET_GO, &self.let_go),
            (PROCESS, &process),
        ] {
            let Some(text) = text else { continue };
            let Some(said) = u8::try_from(text.len()).ok().filter(|said| *said > 0) else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "a field of the frame holds from 1 to {FIELD_MOST} bytes, not {}",
                        text.len()
                    ),
                ));
            };
            if text.chars().any(char::is_control) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "a field of the frame holds no control character",
                ));
            }
            flags |= bit;
            fields.push(said);
            fields.extend_from_slice(text.as_bytes());
        }
        Ok((flags, fields))
    }

    /// The note of the fields that `flags` name at the start of `rest`, the bytes of a frame after
    /// its flags, and the body after them. `None` where the flags hold a bit that this build does
    /// not know, or a field does not read: it runs past the frame, is empty, is no UTF-8, or holds
    /// a control character, or the wait of the shim or the process of its harness is not what a frame
    /// says it by.
    pub(super) fn read(flags: u8, rest: &[u8]) -> Option<(Self, &[u8])> {
        if flags & !KNOWN_FLAGS != 0 {
            return None;
        }
        let mut note = Self::default();
        let mut rest = rest;
        let (mut waited, mut process) = (None, None);
        for (bit, field) in [
            (CLOSED, &mut note.closed),
            (STATED, &mut note.stated),
            (WAITED, &mut waited),
            (LET_GO, &mut note.let_go),
            (PROCESS, &mut process),
        ] {
            if flags & bit == 0 {
                continue;
            }
            let (&said, after) = rest.split_first()?;
            let said = usize::from(said);
            if said == 0 || after.len() < said {
                return None;
            }
            let text = core::str::from_utf8(&after[..said]).ok()?;
            if text.chars().any(char::is_control) {
                return None;
            }
            *field = Some(text.to_owned());
            rest = &after[said..];
        }
        if let Some(text) = waited {
            let wait = Duration::from_millis(text.parse().ok()?).ok()?;
            if wait.as_millis().to_string() != text {
                return None;
            }
            note.waited = Some(wait);
        }
        if let Some(text) = process {
            note.process = Some(Named::read(&text)?);
        }
        Some((note, rest))
    }
}

/// One hook of the spool.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spooled {
    /// The harness that the folder names.
    pub harness: String,
    /// The stamp of the hook.
    pub stamp: Stamp,
    /// The name of the hook in the spool: its file in the form of earlier builds, and for a hook of
    /// a segment the name `<the text of its stamp>.hook` that it would have there (the module doc).
    pub file: PathBuf,
    /// What its frame says beside its body. A frame that does not read says nothing here, and
    /// its read is refused ([`read`]).
    pub note: Note,
    /// Where its body is.
    place: Place,
}

/// Where the body of a hook of the spool is.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Place {
    /// In the file of the hook, of the form of earlier builds.
    File,
    /// In a frame of a segment, or of `open.log`: its offset and its length.
    Frame {
        segment: PathBuf,
        at: u64,
        length: u64,
    },
}

/// What a drain did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Drained {
    /// The hooks taken, which left the spool.
    pub taken: u64,
    /// The files and the frames refused for what they hold, set aside once they were searched.
    pub unread: u64,
    /// Those that stay in the spool, as nothing can search them now or a link stands in the place of a
    /// folder of it ([`aside`]).
    pub stay: u64,
    /// What went from the folder of the unread, and the torn bytes, which never came into it.
    pub gone: aside::Gone,
    /// The files that the system did not let the drain read or move aside now, and the folders that it
    /// did not let it list, left in place for the next pass, each with the kind of the error.
    pub left: Vec<(PathBuf, io::ErrorKind)>,
    /// The files that it refused and could not set aside now, as where the system lets nobody write into the
    /// folder of the unread, each with the kind of the error. It reads them again at each pass, so they are no
    /// files that did not read.
    pub kept: Vec<(PathBuf, io::ErrorKind)>,
}

/// A drain that ended before the last hook of the spool, as on a keeper that is busy (the module
/// doc): why, and what it did up to its end, the files that the system did not let it read among
/// it.
#[derive(Debug)]
pub struct Cut {
    /// Why the drain ended.
    pub error: io::Error,
    /// What the drain did before it ended.
    pub drained: Drained,
    /// What the system let it have before it ended.
    pub got: Box<Got>,
}

impl From<io::Error> for Cut {
    /// A drain that ended before it did anything.
    fn from(error: io::Error) -> Self {
        Self {
            error,
            drained: Drained::default(),
            got: Box::default(),
        }
    }
}

impl From<Cut> for io::Error {
    fn from(cut: Cut) -> Self {
        cut.error
    }
}

impl std::fmt::Display for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.error, f)
    }
}

impl std::error::Error for Cut {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// The error of a take that says that another hands the hook now, as the handing ahead of a hook
/// that ends a turn does: the pass leaves it to that one, and goes on (the module doc).
#[must_use]
pub fn flying() -> io::Error {
    io::Error::new(io::ErrorKind::ResourceBusy, "another hands the hook now")
}

/// The CRC-32C (Castagnoli) of `bytes`, the check of a frame.
#[must_use]
pub fn crc32c(bytes: &[u8]) -> u32 {
    /// The polynomial of CRC-32C, reflected.
    const POLYNOMIAL: u32 = 0x82F6_3B78;
    /// What the eight bits of a byte come to, for each byte.
    static OF_A_BYTE: [u32; 256] = {
        let mut table = [0; 256];
        let mut byte = 0_u32;
        while byte < 256 {
            let (mut crc, mut bit) = (byte, 0);
            while bit < 8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ POLYNOMIAL
                } else {
                    crc >> 1
                };
                bit += 1;
            }
            table[byte as usize] = crc;
            byte += 1;
        }
        table
    };
    let mut crc = !0_u32;
    for byte in bytes {
        let [lowest, ..] = crc.to_le_bytes();
        crc = (crc >> 8) ^ OF_A_BYTE[usize::from(lowest ^ byte)];
    }
    !crc
}

/// The frame of one hook: the mark, the length, the stamp, the flags, the body and the check (the
/// module doc, The appended file), with no field, whatever `flags` say: a test writes the frame of
/// another build through it. A frame of a note is made by [`noted`].
///
/// # Errors
///
/// A body larger than the bound of the input of a hook, as `InvalidInput`.
#[cfg(test)]
pub fn framed(stamp: &Stamp, flags: u8, body: &[u8]) -> io::Result<Vec<u8>> {
    frame_of(stamp, flags, &[], body)
}

/// The frame of one hook and of what `note` says beside it: the flags of the fields of the note,
/// and the fields before the body (the module doc, The appended file). A note that says nothing
/// makes the frame of earlier builds.
///
/// # Errors
///
/// A body larger than the bound of the input of a hook, and a field of the note that is empty,
/// longer than [`FIELD_MOST`] or that holds a control character, as `InvalidInput`.
pub fn noted(stamp: &Stamp, note: &Note, body: &[u8]) -> io::Result<Vec<u8>> {
    let (flags, fields) = note.framed()?;
    frame_of(stamp, flags, &fields, body)
}

/// The frame of one hook with the fields `fields` between its flags and its body.
fn frame_of(stamp: &Stamp, flags: u8, fields: &[u8], body: &[u8]) -> io::Result<Vec<u8>> {
    let text = stamp.text();
    let (Ok(said), true) = (u8::try_from(text.len()), body.len() <= SPOOLED_MOST) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the input is larger than the spool keeps",
        ));
    };
    let inner = 1 + text.len() + 1 + fields.len() + body.len();
    let length = u32::try_from(inner).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut frame = Vec::with_capacity(FRAMING + text.len() + fields.len() + body.len());
    frame.extend_from_slice(&MARK);
    frame.extend_from_slice(&length.to_le_bytes());
    frame.push(said);
    frame.extend_from_slice(text.as_bytes());
    frame.push(flags);
    frame.extend_from_slice(fields);
    frame.extend_from_slice(body);
    let check = crc32c(&frame);
    frame.extend_from_slice(&check.to_le_bytes());
    Ok(frame)
}

/// One whole frame of a file of the spool, as [`frames_of`] reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Frame {
    /// Its offset in the file.
    pub at: u64,
    /// Its length, mark and check with it.
    pub length: u64,
    /// The stamp of its hook.
    pub stamp: Stamp,
    /// Its flags.
    pub flags: u8,
    /// What its fields say, where its flags are known and its fields read.
    pub note: Option<Note>,
}

/// The whole frame at the start of `bytes`: its stamp, its flags, its bytes after the flags, which
/// are its fields and its body ([`Note::read`]), and its length, where one is there.
pub(super) fn frame_at(bytes: &[u8]) -> Option<(Stamp, u8, &[u8], usize)> {
    if bytes.len() < FRAMING || bytes[..MARK.len()] != MARK {
        return None;
    }
    let length = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if !(2..=1 + STAMP_MOST + 1 + FIELDS_MOST + SPOOLED_MOST).contains(&length) {
        return None;
    }
    let end = 12 + length;
    let whole = end + 4;
    if bytes.len() < whole {
        return None;
    }
    let check = u32::from_le_bytes(bytes[end..whole].try_into().ok()?);
    if crc32c(&bytes[..end]) != check {
        return None;
    }
    let said = usize::from(bytes[12]);
    if 1 + said + 1 > length {
        return None;
    }
    let text = core::str::from_utf8(&bytes[13..13 + said]).ok()?;
    let stamp = Stamp::parse(text).ok()?;
    let flags = bytes[13 + said];
    Some((stamp, flags, &bytes[14 + said..end], whole))
}

/// How far it is from the start of `bytes`, where no whole frame begins, to the next mark, or to the end where none
/// follows.
pub(super) fn next_mark(bytes: &[u8]) -> usize {
    let mut windows = bytes.windows(MARK.len()).skip(1);
    let next = windows.position(|window| window == MARK);
    next.map_or(bytes.len(), |next| next + 1)
}

/// The whole frames of the bytes of a file of the spool, in their order, and the ranges of the
/// torn bytes between them, each as its offset and its length: a range that begins with no mark,
/// a frame whose check fails, and one cut short at the end, up to the next mark.
#[must_use]
pub fn frames_of(bytes: &[u8]) -> (Vec<Frame>, Vec<(u64, u64)>) {
    let mut frames = Vec::new();
    let mut torn = Vec::new();
    let mut at = 0;
    let mut torn_from: Option<usize> = None;
    while at < bytes.len() {
        if let Some((stamp, flags, rest, length)) = frame_at(&bytes[at..]) {
            if let Some(from) = torn_from.take() {
                torn.push((from as u64, (at - from) as u64));
            }
            frames.push(Frame {
                at: at as u64,
                length: length as u64,
                stamp,
                flags,
                note: Note::read(flags, rest).map(|(note, _)| note),
            });
            at += length;
            continue;
        }
        torn_from.get_or_insert(at);
        at += next_mark(&bytes[at..]);
    }
    if let Some(from) = torn_from {
        torn.push((from as u64, (bytes.len() - from) as u64));
    }
    (frames, torn)
}

/// Whether to take the lock of a file of the spool shared, as a writer does, or exclusive, as the
/// drain does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lock {
    /// A writer's: writers hold it together.
    Shared,
    /// The drain's: it waits for every writer that holds the shared lock.
    Exclusive,
}

/// A handle of a file of the spool through which the spool takes a lock ([`locked`]), and the only
/// one through which it can: it lets go of its lock before it closes the file, however it is
/// dropped, so that no copy of the handle that a child process holds between its fork and its exec
/// keeps the lock past the spool's use of the file (the module doc, The appended file). It reads
/// and writes as the file does.
#[derive(Debug)]
pub struct Handle(File);

impl Handle {
    /// The handle of the open file `file`, which holds no lock of the spool yet.
    #[must_use]
    pub const fn new(file: File) -> Self {
        Self(file)
    }
}

impl core::ops::Deref for Handle {
    type Target = File;

    fn deref(&self) -> &File {
        &self.0
    }
}

impl core::ops::DerefMut for Handle {
    fn deref_mut(&mut self) -> &mut File {
        &mut self.0
    }
}

impl Drop for Handle {
    /// Lets go of the lock that the handle holds, before the file closes. A handle that holds no
    /// lock is refused the unlock on Windows, and the close changes nothing more, so the error of
    /// the unlock is not kept.
    fn drop(&mut self) {
        let _ = unlocked(&self.0);
    }
}

/// Takes the lock of a file of the spool, which the handle holds until it lets go of it as it
/// closes ([`Handle`]): shared for a writer, which appends under it, and exclusive for the drain,
/// which so waits for every writer inside its write (the module doc, The appended file). With
/// `wait` it waits for the lock and gives `true`; without, it gives `false` at once where another
/// holds a lock that refuses it.
///
/// On Windows it is the lock of one byte far past any end of the file, taken with `LockFileEx`, and
/// not of the whole file: a lock of the whole file, as `File::lock_shared` takes it, is refused on
/// a handle opened to append alone, and refuses every write under it, the locking handle's own too.
/// A lock of a byte that no write reaches refuses none, and the handle is opened to read and to
/// append, which the lock needs. On the other systems it is the lock of `flock`, which refuses no
/// write.
///
/// # Errors
///
/// The error of the system.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "LockFileEx of a range of a file, which the standard library does not give: its lock is of the whole file"
)]
pub fn locked(file: &Handle, how: Lock, wait: bool) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION;
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
    };
    let mut overlapped = far_byte();
    let flags = match how {
        Lock::Shared => 0,
        Lock::Exclusive => LOCKFILE_EXCLUSIVE_LOCK,
    } | if wait { 0 } else { LOCKFILE_FAIL_IMMEDIATELY };
    // SAFETY: the handle is open for as long as the call runs, and the handle is not opened for
    // overlapped reads and writes, so the call returns once it took the lock or failed, and the
    // structure outlives it.
    let done = unsafe { LockFileEx(file.as_raw_handle(), flags, 0, 1, 0, &raw mut overlapped) };
    if done != 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(code) if !wait && u32::try_from(code) == Ok(ERROR_LOCK_VIOLATION) => Ok(false),
        _ => Err(error),
    }
}

/// The place of the byte whose lock is the lock of a file of the spool on Windows ([`FAR`]), as
/// `LockFileEx` and `UnlockFileEx` take it.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "a structure of the system for LockFileEx and UnlockFileEx, made of zeros"
)]
fn far_byte() -> windows_sys::Win32::System::IO::OVERLAPPED {
    // SAFETY: a structure of plain values, for which all zeros is the offset 0 and no event.
    let mut overlapped: windows_sys::Win32::System::IO::OVERLAPPED = unsafe { core::mem::zeroed() };
    overlapped.Anonymous.Anonymous.Offset = 0;
    overlapped.Anonymous.Anonymous.OffsetHigh = u32::try_from(FAR >> 32)
        .unwrap_or_else(|_| unreachable!("the offset of the lock is below 2^64"));
    overlapped
}

/// Lets go of the lock of a file of the spool that `file` holds ([`Handle`]): of the byte that
/// [`locked`] locks, with `UnlockFileEx`, since the unlock of the standard library is of the
/// whole file. The system refuses it to a handle that holds no lock of that byte, with
/// `ERROR_NOT_LOCKED`, and the lock of another handle stays.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "UnlockFileEx of a range of a file, which the standard library does not give: its unlock is of the whole file"
)]
fn unlocked(file: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::UnlockFileEx;
    let mut overlapped = far_byte();
    // SAFETY: the handle is open for as long as the call runs, and the handle is not opened for
    // overlapped reads and writes, so the call returns once it let go of the lock or failed, and
    // the structure outlives it.
    let done = unsafe { UnlockFileEx(file.as_raw_handle(), 0, 1, 0, &raw mut overlapped) };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Lets go of the lock of a file of the spool that `file` holds ([`Handle`]): of `flock`, for
/// every copy of the handle. A handle that holds no lock holds none after it.
#[cfg(not(windows))]
fn unlocked(file: &File) -> io::Result<()> {
    file.unlock()
}

/// Takes the lock of a file of the spool (the doc of the lock on Windows above): `flock`, which
/// refuses no write.
///
/// # Errors
///
/// The error of the system.
#[cfg(not(windows))]
pub fn locked(file: &Handle, how: Lock, wait: bool) -> io::Result<bool> {
    let tried = match (how, wait) {
        (Lock::Shared, true) => return file.lock_shared().map(|()| true),
        (Lock::Exclusive, true) => return file.lock().map(|()| true),
        (Lock::Shared, false) => file.try_lock_shared(),
        (Lock::Exclusive, false) => file.try_lock(),
    };
    match tried {
        Ok(()) => Ok(true),
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Whether the open file `file` is still the file named `path`: where the drain or another writer
/// renamed it between the open and the lock, it is not.
///
/// # Errors
///
/// The error of the system, but for a name that is not there, which is `false`.
#[cfg(unix)]
pub fn is_named(file: &File, path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let held = file.metadata()?;
    match fs::metadata(path) {
        Ok(named) => Ok((held.dev(), held.ino()) == (named.dev(), named.ino())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether the open file `file` is still the file named `path` (the doc of the check on Unix
/// above): the name that the system gives the handle now, which a rename changes. The check needs
/// its last part alone, so the system is asked for the path without its volume, which it gives on
/// a volume that has no letter of a drive as well.
///
/// # Errors
///
/// The error of the system.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "GetFinalPathNameByHandleW, the name of an open file now, which the standard library does not give"
)]
pub fn is_named(file: &File, path: &Path) -> io::Result<bool> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::Storage::FileSystem::{GetFinalPathNameByHandleW, VOLUME_NAME_NONE};
    let mut name = vec![0_u16; 512];
    loop {
        let room = u32::try_from(name.len()).unwrap_or(u32::MAX);
        // SAFETY: the handle is open for as long as the call runs, and the call writes at most
        // `room` units into the buffer.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                name.as_mut_ptr(),
                room,
                VOLUME_NAME_NONE,
            )
        };
        let length = length as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length < name.len() {
            name.truncate(length);
            break;
        }
        name.resize(length + 1, 0);
    }
    let now = PathBuf::from(OsString::from_wide(&name));
    Ok(match (now.file_name(), path.file_name()) {
        (Some(now), Some(named)) => now.eq_ignore_ascii_case(named),
        _ => false,
    })
}

/// Opens `open.log` at `path` to read and to append, as a writer opens it, with every share of
/// the system, and creates it for its user alone where it is not there, in one call, so that a
/// writer never meets the file in the instant in which another creates it (`home.rs`).
fn opened_to_append(path: &Path) -> io::Result<Handle> {
    #[cfg(test)]
    if let Some(held) = testing::open() {
        return Err(held);
    }
    append_own(path).map(Handle::new)
}

/// Whether the open of `open.log` failed as another program holds the file now (the module doc,
/// The appended file): under an oplock or a lease, which the open refuses as `WouldBlock` rather
/// than wait, or on Windows opened without the share of writing.
fn held(error: &io::Error) -> bool {
    #[cfg(windows)]
    if error.raw_os_error()
        == Some(windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION.cast_signed())
    {
        return true;
    }
    error.kind() == io::ErrorKind::WouldBlock
}

/// Reads the body of a hook of the spool: at most the bound of the input of a hook, where the file
/// is the user's own (the module doc of `home.rs`, The readers); for a hook of a segment, its frame,
/// whose check holds. A test counts the reads of its thread ([`testing::reads`]), and refuses the
/// next of them through [`testing::refuse_reads`].
fn read_body(hook: &Spooled) -> io::Result<Vec<u8>> {
    #[cfg(test)]
    if let Some(refused) = testing::read() {
        return Err(refused);
    }
    match &hook.place {
        Place::File => read_own(&hook.file, SPOOLED_MOST),
        Place::Frame {
            segment,
            at,
            length,
        } => {
            let mut file = open_own(segment)?;
            file.seek(SeekFrom::Start(*at))?;
            let mut bytes = vec![0; usize::try_from(*length).unwrap_or(usize::MAX)];
            file.read_exact(&mut bytes)?;
            match frame_at(&bytes) {
                Some((stamp, flags, rest, _)) if stamp == hook.stamp => {
                    if (flags & !KNOWN_FLAGS) != 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!(
                                "the frame of the hook holds flags that this build does not know: {flags:#010b}"
                            ),
                        ));
                    }
                    match Note::read(flags, rest) {
                        Some((_, body)) => Ok(body.to_vec()),
                        None => Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "a field of the frame of the hook does not read",
                        )),
                    }
                }
                // A frame of another hook at its place: its segment was settled meanwhile, and its
                // hook written again elsewhere or taken.
                Some(_) => Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "the frame of the hook was settled meanwhile",
                )),
                None => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the frame of the hook does not read",
                )),
            }
        }
    }
}

/// Reads the body of the hook `hook` of the spool, as a pass reads it: one whose content does not
/// read, as a frame whose flags hold a bit that this build does not know ([`KNOWN_FLAGS`]) or
/// whose field does not read, is an error of the kind `InvalidData`, and one that the system does
/// not let the daemon read now an error of another kind.
pub fn read(hook: &Spooled) -> io::Result<Vec<u8>> {
    read_body(hook)
}

/// Whether the hook `hook` may still be in the spool: its file is there, or its segment, or a
/// segment of its folder holds a whole frame of its stamp, as one that a pass or a handing wrote
/// again holds the hooks that it left (the module doc, The drain). A hook that was settled since it
/// was read is not. What the system does not let this read counts as there, so that a hook is
/// never passed over: one handed again is taken once (`taken.rs`).
#[must_use]
pub fn there(hook: &Spooled) -> bool {
    let segment = match &hook.place {
        Place::File => return !matches!(hook.file.try_exists(), Ok(false)),
        Place::Frame { segment, .. } => segment,
    };
    if !matches!(segment.try_exists(), Ok(false)) {
        return true;
    }
    let Some(folder) = segment.parent() else {
        return true;
    };
    let Ok(files) = listed(folder) else {
        return true;
    };
    files.into_iter().any(|file| {
        let Ok(file) = file else {
            return true;
        };
        let path = file.path();
        path.extension().is_some_and(|ending| ending == SEGMENT)
            && read_own(&path, SEGMENT_MOST).map_or(true, |bytes| {
                frames_of(&bytes)
                    .0
                    .iter()
                    .any(|frame| frame.stamp == hook.stamp)
            })
    })
}

/// A name of a harness that names one folder of the spool and nothing above it.
pub(super) fn plain(harness: &str) -> bool {
    !harness.is_empty()
        && harness != "."
        && harness != ".."
        && harness
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// The order of the spool: by the time of the stamps, then by their seeds, then by harness.
fn order(one: &Spooled, other: &Spooled) -> Ordering {
    (one.stamp.at, one.stamp.seed, &one.harness).cmp(&(
        other.stamp.at,
        other.stamp.seed,
        &other.harness,
    ))
}

/// Lists a folder of the spool. Every listing of this module passes here, so that a test counts
/// them (`keeping_lists_no_folder_but_at_the_rename`).
fn listed(folder: &Path) -> io::Result<fs::ReadDir> {
    #[cfg(test)]
    tests::LISTINGS.with(|listings| listings.set(listings.get() + 1));
    fs::read_dir(folder)
}

/// Lists the folder of a harness that the system lets the daemon enter. A folder with the right to read and
/// without the one to enter lists on Unix, and nothing in it reads: the search for a name in it fails, also
/// where nothing bears that name.
///
/// # Errors
///
/// The error of the search or of the listing.
fn entered(folder: &Path) -> io::Result<fs::ReadDir> {
    folder.join("none").try_exists()?;
    listed(folder)
}

/// The bytes of the files of a harness's folder, but those set aside.
fn bytes_of(folder: &Path) -> io::Result<u64> {
    let mut bytes = 0_u64;
    for file in listed(folder)? {
        let file = file?;
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if metadata.is_file() {
            bytes = bytes.saturating_add(metadata.len());
        }
    }
    Ok(bytes)
}

/// The lock of the renames and the settlings of segments in this process, and of what is set aside
/// into the folder of the unread: a pass and the handing ahead of an end may run at one moment,
/// and each takes a name for a new segment, and one in the folder of the unread. A scan holds it
/// while it lists the folder of a harness ([`scanned`]), since on Windows a listing that a rename
/// runs beside may name the file under neither of its names.
static SEGMENTS: Mutex<()> = Mutex::new(());

/// The number of the next segment of the drain that this process names. It only grows, so that no
/// name is given twice while a pass or a handing may still hold a scan of an earlier file of that
/// name, and read or remove by its name a file that is no longer the one that it scanned.
static NEXT_SEGMENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A name for a new segment of the drain in `folder`, `d<n>.seg`, that no file has and that this
/// process never gave before ([`NEXT_SEGMENT`]), under the lock of [`SEGMENTS`].
///
/// # Errors
///
/// The error of the first look for a file of such a name, as in a folder that the system does not let
/// the daemon enter: every other name would give it as well, so a search that went on would never end,
/// and would hold the lock for good.
fn new_segment(folder: &Path) -> io::Result<PathBuf> {
    loop {
        let n = NEXT_SEGMENT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = folder.join(format!("d{n}.{SEGMENT}"));
        if !name.try_exists()? {
            return Ok(name);
        }
    }
}

/// Renames `open.log` of `folder` to a new segment, so that the writers after it open a new file
/// (the module doc, The drain). A file that is not there is nothing to do, and so is one that
/// holds nothing: a writer has just made it and is about to write, and a rename would send it to
/// open the file again, as often as passes come between its open and its lock. A rename that the
/// system refuses for now, or the search for its name ([`new_segment`]), leaves the file for the next
/// pass, and gives the file with the kind of the error. Where the system does not let the daemon into
/// `folder` itself ([`entered`]), it gives the folder instead, as nothing in it reads.
fn sealed(folder: &Path) -> Option<(PathBuf, io::ErrorKind)> {
    let open = folder.join(OPEN);
    let refused = |error: &io::Error| {
        let closed = entered(folder).is_err();
        let what = if closed { folder } else { open.as_path() };
        Some((what.to_owned(), error.kind()))
    };
    match fs::metadata(&open) {
        Ok(metadata) if metadata.len() == 0 => return None,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        _ => {}
    }
    #[cfg(test)]
    if let Some(error) = testing::seal() {
        return refused(&error);
    }
    let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
    match new_segment(folder).and_then(|name| fs::rename(&open, name)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => refused(&error),
        _ => None,
    }
}

/// One segment of a harness, or its `open.log`, as a drain read it.
#[derive(Debug)]
struct Segment {
    /// The file.
    file: PathBuf,
    /// Its whole frames, as hooks, in the order of the file.
    hooks: Vec<Spooled>,
    /// The ranges of its torn bytes.
    torn: Vec<(u64, u64)>,
}

/// How often the drain asks for the exclusive lock of a segment without waiting, yielding between
/// two asks, before it tells its [`Policy`] that writers hold it: a writer holds its shared lock
/// for one call of `write`, so a writer that keeps it past these asks is not running, and the
/// drain does not wait for it (the module doc, The drain).
const LOCK_TRIES: u32 = 1000;

/// What holds a scan up at a segment as it asks its [`Policy`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// Nothing yet: the scan is about to ask for the lock of the segment.
    Not,
    /// Writers, through `LOCK_TRIES` asks for its lock.
    ByWriters,
    /// The system, with an error of this kind.
    BySystem(io::ErrorKind),
}

/// What a drain does about the lock of each segment that it reads: it is asked before the lock of
/// each segment with [`Held::Not`], and again each time that writers held the lock
/// through `LOCK_TRIES` asks, or that the system refused the lock or the read of the segment, or
/// the rename of `open.log` or the listing of the folder (each given as the segment), now
/// ([`read_segment`], [`sealed_as`], [`files_of`]).
/// `Ok(true)` asks for the lock, the read or the rename (again), `Ok(false)` leaves the
/// segment to a later pass, and an error ends the scan (the module doc, The drain). A pass leaves
/// a segment that writers hold; the handing ahead of an end asks again within its budget, and ends
/// at it ([`Handing::segment`]).
type Policy<'a> = &'a mut dyn FnMut(&Path, Held) -> io::Result<bool>;

/// What a [`Policy`] asks, apart from the borrow that holds it, so that a scan lends its policy
/// for one segment at a time ([`read_segment`], [`sealed_as`]).
type Asks<'a> = dyn FnMut(&Path, Held) -> io::Result<bool> + 'a;

/// The lock of a segment, as [`lock_of`] asked for it.
enum Locked {
    /// The exclusive lock, which the handle holds until it lets go of it as it closes.
    Held(Handle),
    /// Writers held it, and the policy left the segment to a later pass.
    Left,
    /// The policy ended the scan, with this error.
    Ended(io::Error),
}

/// Asks for the exclusive lock of the segment `file` as `policy` says, without waiting: no writer
/// that stopped inside its write holds the drain ([`Policy`]).
fn lock_of(file: &Path, policy: Policy<'_>) -> io::Result<Locked> {
    let mut held = Held::Not;
    let mut handle = None;
    loop {
        match policy(file, held) {
            Ok(true) => {}
            Ok(false) => return Ok(Locked::Left),
            Err(error) => return Ok(Locked::Ended(error)),
        }
        let opened = match handle.take() {
            Some(opened) => opened,
            None => Handle::new(open_own(file)?),
        };
        for _ in 0..LOCK_TRIES {
            if locked(&opened, Lock::Exclusive, false)? {
                #[cfg(test)]
                testing::segment_locked(file);
                return Ok(Locked::Held(opened));
            }
            std::thread::yield_now();
        }
        handle = Some(opened);
        held = Held::ByWriters;
    }
}

/// Reads the segment `file` of `harness` whole, under `held`, its exclusive lock, where it is
/// given ([`lock_of`]), and lets go of the lock once it read it. Without it, a frame that a writer
/// is inside reads as torn.
fn segment(harness: &str, file: &Path, held: Option<Handle>) -> io::Result<Segment> {
    let bytes = read_own(file, SEGMENT_MOST)?;
    drop(held);
    let (frames, torn) = frames_of(&bytes);
    let folder = file.parent().unwrap_or(file);
    let hooks = frames
        .into_iter()
        .map(|frame| Spooled {
            harness: harness.to_owned(),
            file: folder.join(format!("{}.{ENDING}", frame.stamp.text())),
            stamp: frame.stamp,
            note: frame.note.unwrap_or_default(),
            place: Place::Frame {
                segment: file.to_path_buf(),
                at: frame.at,
                length: frame.length,
            },
        })
        .collect();
    Ok(Segment {
        file: file.to_path_buf(),
        hooks,
        torn,
    })
}

/// Takes for the drain the file `file` under its name of writing, `<name>.seg.new`, where no writer
/// holds it: one that a writer that kept its frame apart left as it stopped between its create and
/// its rename (the module doc, The appended file). It renames the file to a new segment of the
/// drain under its exclusive lock, so that the pass reads its frame, and counts as torn what
/// the writer cut short. A file whose writer holds its lock is left to it, and so is one that the
/// system does not let the drain open now. Gives whether it took the file.
fn salvaged(file: &Path) -> io::Result<bool> {
    let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
    let opened = match open_own(file) {
        Ok(opened) => Handle::new(opened),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !locked(&opened, Lock::Exclusive, false)? {
        return Ok(false);
    }
    let folder = file.parent().unwrap_or(file);
    match new_segment(folder).and_then(|name| fs::rename(file, name)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        renamed => Ok(renamed.is_ok()),
    }
}

/// What one file of a harness's folder is.
enum Found {
    /// A hook in its own file, of the form of earlier builds.
    Hook(Box<Spooled>),
    /// A segment.
    Segment,
    /// The appended file.
    Open,
    /// A segment under its name of writing, `<name>.seg.new`, which a writer that keeps its frame
    /// apart holds until it renames it.
    Writing,
    /// A file that does not read.
    Unread(PathBuf),
    /// Neither: a file under its name of writing, or the folder of the unread.
    Other,
}

/// What the file at `path`, in the folder of `harness`, is.
fn found(harness: &str, path: PathBuf) -> Found {
    if path.is_dir() {
        return Found::Other;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return Found::Unread(path);
    };
    if name == OPEN {
        return Found::Open;
    }
    if name.ends_with(&format!(".{SEGMENT}")) {
        return Found::Segment;
    }
    if name.ends_with(&format!(".{SEGMENT}.new")) {
        return Found::Writing;
    }
    let Some(stem) = name.strip_suffix(&format!(".{ENDING}")) else {
        // A file under its name of writing, `<name>.new`, is not whole yet.
        return if name.ends_with(".new") {
            Found::Other
        } else {
            Found::Unread(path)
        };
    };
    match Stamp::parse(stem) {
        Ok(stamp) => Found::Hook(Box::new(Spooled {
            harness: harness.to_owned(),
            stamp,
            file: path,
            note: Note::default(),
            place: Place::File,
        })),
        Err(_) => Found::Unread(path),
    }
}

/// What the system let a scan have of what it may refuse: the folders that the scan entered and listed, each
/// `open.log` that it could rename or that was not there, and the segments that it read.
#[derive(Debug, Default)]
pub struct Got(BTreeSet<PathBuf>);

impl Got {
    /// Whether the scan had the folder or the file at `path`.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        self.0.contains(path)
    }

    /// The folders and the files `paths`, for a test.
    #[cfg(test)]
    pub(crate) fn of<const N: usize>(paths: [PathBuf; N]) -> Self {
        Self(BTreeSet::from(paths))
    }
}

/// What a scan of the spool of a home found.
#[derive(Debug, Default)]
struct Scan {
    /// Its hooks, in the order of their stamps.
    hooks: Vec<Spooled>,
    /// The files that do not read.
    unread: Vec<PathBuf>,
    /// The segments that it read, with their hooks.
    segments: Vec<Segment>,
    /// The segments that the system did not let it read now, those whose lock writers held, and the
    /// folders that the system did not let it list, with the kind of the error.
    left: Vec<(PathBuf, io::ErrorKind)>,
    /// What the system let it have.
    got: Got,
    /// The error with which its [`Policy`] ended it, before the segments after it.
    ended: Option<io::Error>,
}

/// How often a scan lists the folder of a harness, at most, where a file that its listing named was
/// gone at its lock or its read: its hooks moved meanwhile, as a pass or a writer renamed
/// `open.log`, or a pass or a handing wrote a segment again, to a name that the listing did not
/// hold, so the folder is listed again ([`scanned`]).
const LISTINGS_MOST: u32 = 16;

/// What became of the read of one segment, or of `open.log`, in a scan ([`read_segment`]).
enum Read {
    /// The segment, with its hooks.
    Whole(Segment),
    /// It was gone at its lock or its read: its hooks moved to a name that the listing did not
    /// hold, or left the spool.
    Gone,
    /// It was left to a later pass, with the kind of what refused it.
    Left(io::ErrorKind),
    /// The policy ended the scan, with this error.
    Ended(io::Error),
}

/// Reads the segment `file` of `harness`. With `policy`, as a drain reads it, under its exclusive
/// lock as the policy says ([`lock_of`]); and a lock or a read that the system refused now asks the
/// policy again, as writers that held the lock do, so that what the drain did not read is never
/// taken for what is not there: a pass leaves the segment, and the handing ahead of an end reads it
/// again within its budget, and ends at it ([`Handing::segment`]).
fn read_segment(harness: &str, file: &Path, policy: Option<&mut Asks<'_>>) -> Read {
    let Some(policy) = policy else {
        return match segment(harness, file, None) {
            Ok(segment) => Read::Whole(segment),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Read::Gone,
            Err(error) => Read::Left(error.kind()),
        };
    };
    loop {
        let refused = match lock_of(file, &mut *policy) {
            Ok(Locked::Held(held)) => match segment(harness, file, Some(held)) {
                Ok(segment) => return Read::Whole(segment),
                Err(error) => error,
            },
            Ok(Locked::Left) => return Read::Left(io::ErrorKind::WouldBlock),
            Ok(Locked::Ended(error)) => return Read::Ended(error),
            Err(error) => error,
        };
        if refused.kind() == io::ErrorKind::NotFound {
            return Read::Gone;
        }
        match policy(file, Held::BySystem(refused.kind())) {
            Ok(true) => {}
            Ok(false) => return Read::Left(refused.kind()),
            Err(error) => return Read::Ended(error),
        }
    }
}

/// Renames `open.log` of `folder` to a segment as [`sealed`] does, under `policy`: a rename that
/// the system refused now asks the policy again, as writers that held the lock of a segment do, so
/// that the handing ahead of an end never passes over the hooks of `open.log` (the module doc,
/// Before a hook that ends a turn or a session). It gives the file that is left, with the kind of
/// the error, where the policy leaves it, as a pass does, or `folder` where the system lets nobody into it.
///
/// # Errors
///
/// The error with which the policy ended the scan.
fn sealed_as(folder: &Path, policy: &mut Asks<'_>) -> io::Result<Option<(PathBuf, io::ErrorKind)>> {
    loop {
        let Some((refused, kind)) = sealed(folder) else {
            return Ok(None);
        };
        if !policy(&refused, Held::BySystem(kind))? {
            return Ok(Some((refused, kind)));
        }
    }
}

/// The files of `folder`, the folder of a harness, listed under the lock of the renames of this process
/// ([`SEGMENTS`]), as a listing that a rename runs beside may name neither name of the file on Windows.
/// With `policy`, a listing that the system refused now asks the policy again, as [`sealed_as`] does, and so does
/// a folder that lists and that nobody enters ([`entered`]). Where the policy leaves the folder, and without one,
/// this gives the kind of the error. A folder that went meanwhile holds nothing.
///
/// # Errors
///
/// The error with which the policy ended the scan.
fn files_of(
    folder: &Path,
    mut policy: Option<&mut Asks<'_>>,
) -> io::Result<Result<Vec<PathBuf>, io::ErrorKind>> {
    loop {
        let files = {
            let _renames = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
            entered(folder).and_then(|files| {
                files
                    .map(|file| file.map(|file| file.path()))
                    .collect::<io::Result<Vec<PathBuf>>>()
            })
        };
        let refused = match files {
            Ok(files) => return Ok(Ok(files)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Ok(Vec::new())),
            Err(error) => error.kind(),
        };
        let again = match policy.as_deref_mut() {
            Some(policy) => policy(folder, Held::BySystem(refused))?,
            None => false,
        };
        if !again {
            return Ok(Err(refused));
        }
    }
}

/// Puts the hooks of a scan in the order of their stamps, each once: where two files gave one hook,
/// as a segment and the segment that a pass wrote from it again while the scan listed the folder
/// once more, the one read last is kept, as the place where the hook is now.
fn ordered(hooks: &mut Vec<Spooled>) {
    hooks.reverse();
    hooks.sort_by(order);
    hooks.dedup_by(|later, kept| later.file == kept.file);
}

/// Scans the spool of a home. With `seal`, a [`Policy`], as a drain scans it, it renames each
/// `open.log` to a segment first ([`sealed_as`]), and reads the hooks of the files and of the
/// segments, each segment under its exclusive lock as the policy says ([`read_segment`]); and it
/// removes the count of a harness's spool of earlier builds once the harness's folder holds no
/// file of that form ([`COUNT`]). Without, it reads those of each `open.log` as well, and takes
/// no lock and renames nothing, so that it holds no writer. A home without a spool holds nothing.
///
/// It lists the folder of each harness under the lock of the renames of this process
/// ([`SEGMENTS`]; the module doc, Before a hook that ends a turn or a session). Where a file that
/// the listing of a folder named was gone at its lock or its read, its hooks moved to a name that
/// the listing did not hold, or left the spool: the scan lists the folder again and reads the
/// files that it did not read yet, [`LISTINGS_MOST`] times at most. A folder whose files are still
/// gone at the last listing ends the scan, under a policy, and is the error of the scan without,
/// so that no scan gives a spool that holds a hook as one without it. A file whose read the system
/// refused now is in [`Scan::left`], which [`waiting`] gives as its error. So is a folder that the
/// system does not let the scan list, whole, where the policy leaves it ([`files_of`]), and the scan
/// goes on to the others.
fn scanned(home: &Path, mut seal: Option<Policy<'_>>) -> io::Result<Scan> {
    let mut scan = Scan::default();
    let folders = match listed(&home.join(SPOOL)) {
        Ok(folders) => folders,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(scan),
        Err(error) => return Err(error),
    };
    'folders: for folder in folders {
        let folder = folder?;
        let Some(harness) = folder.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !folder.file_type()?.is_dir() || !plain(&harness) {
            continue;
        }
        let folder = folder.path();
        if let Some(policy) = seal.as_deref_mut() {
            match sealed_as(&folder, policy) {
                // Nothing in a folder that lets nobody in reads, so it waits whole.
                Ok(Some((refused, kind))) if refused == folder => {
                    scan.left.push((refused, kind));
                    continue;
                }
                Ok(Some(refused)) => scan.left.push(refused),
                Ok(None) => {
                    scan.got.0.insert(folder.join(OPEN));
                }
                Err(error) => {
                    scan.ended = Some(error);
                    ordered(&mut scan.hooks);
                    return Ok(scan);
                }
            }
        }
        let mut earlier = false;
        let mut read = BTreeSet::new();
        for listing in 1..=LISTINGS_MOST {
            let files = match files_of(&folder, seal.as_deref_mut()) {
                Ok(Ok(files)) => files,
                Ok(Err(kind)) => {
                    // The folder waits whole, so it is named, and not its `open.log` beside it.
                    scan.left
                        .retain(|(file, _)| file.parent() != Some(folder.as_path()));
                    scan.left.push((folder, kind));
                    continue 'folders;
                }
                Err(error) => {
                    scan.ended = Some(error);
                    ordered(&mut scan.hooks);
                    return Ok(scan);
                }
            };
            scan.got.0.insert(folder.clone());
            #[cfg(test)]
            testing::folder_listed(&folder);
            let mut gone = false;
            for path in files {
                if !read.insert(path.clone()) {
                    continue;
                }
                match found(&harness, path.clone()) {
                    Found::Hook(hook) => {
                        earlier = true;
                        scan.hooks.push(*hook);
                    }
                    Found::Unread(path) => scan.unread.push(path),
                    Found::Other => {}
                    Found::Writing => {
                        if seal.is_some() {
                            match salvaged(&path) {
                                // Its frame is read under the name of a segment of the drain.
                                Ok(true) => gone = true,
                                Ok(false) => {}
                                Err(error) => scan.left.push((path, error.kind())),
                            }
                        }
                    }
                    Found::Open if seal.is_some() => {}
                    Found::Open | Found::Segment => {
                        match read_segment(&harness, &path, seal.as_deref_mut()) {
                            Read::Whole(segment) => {
                                scan.hooks.extend(segment.hooks.iter().cloned());
                                scan.segments.push(segment);
                                scan.got.0.insert(path);
                            }
                            Read::Gone => {
                                // A later file of its name, as a new `open.log`, is read.
                                read.remove(&path);
                                gone = true;
                            }
                            Read::Left(kind) => scan.left.push((path, kind)),
                            Read::Ended(error) => {
                                scan.ended = Some(error);
                                ordered(&mut scan.hooks);
                                return Ok(scan);
                            }
                        }
                    }
                }
            }
            if !gone {
                break;
            }
            if listing == LISTINGS_MOST {
                let error = io::Error::other(format!(
                    "the files of the spool of {harness} moved under each of {LISTINGS_MOST} listings"
                ));
                if seal.is_none() {
                    return Err(error);
                }
                scan.ended = Some(error);
                ordered(&mut scan.hooks);
                return Ok(scan);
            }
        }
        if seal.is_some() && !earlier {
            // A count that is not there, or that the system does not let the drain remove now, is
            // no error: the next pass removes it.
            let count = home.join(SPOOL).join(format!("{harness}.{COUNT}"));
            if !aside::is_count(&count) {
                let _ = fs::remove_file(count);
            }
        }
    }
    ordered(&mut scan.hooks);
    Ok(scan)
}

/// The hooks of the spool of a home, in the order of their stamps: those of its files, of its
/// segments, and of each `open.log`, which this neither renames nor locks, each once. A file that a
/// pass renames or settles while this lists its folder is found under its new name (`scanned`).
///
/// # Errors
///
/// An error of the file system; a file whose read the system refused now, as while another
/// program holds it without the share of reading, with the kind of the first such error; and a
/// folder whose files moved under each of `LISTINGS_MOST` listings: so that no spool that holds
/// a hook reads as one without it.
pub fn waiting(home: &Path) -> io::Result<Vec<Spooled>> {
    let scan = scanned(home, None)?;
    if let Some((file, kind)) = scan.left.first() {
        return Err(io::Error::new(
            *kind,
            format!(
                "{} of the spool did not read now ({} files did not)",
                file.display(),
                scan.left.len()
            ),
        ));
    }
    Ok(scan.hooks)
}

/// The hooks of the spool as [`waiting`] gives them, but for the folders that the system does not let the
/// daemon list now, which it gives beside them: what they hold is not known.
///
/// # Errors
///
/// As [`waiting`], but for such a folder.
pub fn waiting_beside(home: &Path) -> io::Result<(Vec<Spooled>, Vec<PathBuf>)> {
    let scan = scanned(home, None)?;
    let spool = home.join(SPOOL);
    let mut closed = Vec::new();
    for (path, kind) in scan.left {
        if path.parent() != Some(&*spool) {
            return Err(kind.into());
        }
        closed.push(path);
    }
    Ok((scan.hooks, closed))
}

/// The [`Policy`] of a pass: it leaves a segment whose lock writers hold to the next pass, and what the system
/// refuses now.
fn passing(_: &Path, held: Held) -> io::Result<bool> {
    Ok(held == Held::Not)
}

/// Keeps the body of one hook of `harness` in the spool of `home` under its stamp, as the module
/// doc says: the one writer of the spool, which the shim (block B12) calls where it could not hand
/// the hook over, so that the form of the spool is said in this module alone. A spool that holds
/// the bytes of `bound` keeps nothing (the module doc, The bound). Its frame says nothing beside
/// the body; [`keep_noted`] keeps one that does.
pub fn keep(
    home: &Path,
    harness: &str,
    stamp: &Stamp,
    body: &[u8],
    bound: &Bound,
) -> io::Result<Kept> {
    keep_noted(home, harness, stamp, &Note::default(), body, bound)
}

/// Keeps the body of one hook as [`keep`] does, in a frame that says what `note` says beside it:
/// the rule that closed its point while the shim reached no daemon, and the version of the harness
/// that the hook stated (the module doc, The appended file).
///
/// # Errors
///
/// As [`keep`], and a field of the note that is empty, longer than [`FIELD_MOST`] or that holds
/// a control character, as `InvalidInput`.
pub fn keep_noted(
    home: &Path,
    harness: &str,
    stamp: &Stamp,
    note: &Note,
    body: &[u8],
    bound: &Bound,
) -> io::Result<Kept> {
    if !plain(harness) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{harness:?} names no harness of the spool"),
        ));
    }
    let frame = noted(stamp, note, body)?;
    let size = u64::try_from(frame.len()).unwrap_or(u64::MAX);
    if size > bound.bytes {
        return Ok(Kept::Full(Full::Bytes));
    }
    make_own_folder(home)?;
    make_own_folder(&home.join(SPOOL))?;
    let folder = home.join(SPOOL).join(harness);
    make_own_folder(&folder)?;
    let open = folder.join(OPEN);
    let mut unnamed = None;
    let mut misnamed = 0_u32;
    let mut within = false;
    for _ in 0..OPENS {
        let mut file = match opened_to_append(&open) {
            Ok(file) => file,
            Err(error) if held(&error) => return kept_apart(&folder, stamp, &frame, bound),
            Err(error) => return Err(error),
        };
        #[cfg(test)]
        testing::opened(&open);
        // The drain takes the exclusive lock of a file only once it renamed it, so a writer that
        // finds it held opens the file of the name again at once, rather than wait for the drain
        // to read the file and so fall into step with its passes.
        if !locked(&file, Lock::Shared, false)? {
            misnamed += 1;
            continue;
        }
        // A file that the drain renamed, and removed once it took its hooks, may not even give its
        // name now: either way, the writer opens the file of the name again.
        match is_named(&file, &open) {
            Ok(true) => {}
            Ok(false) => {
                misnamed += 1;
                continue;
            }
            Err(error) => {
                unnamed = Some(error);
                continue;
            }
        }
        let held = file.metadata()?.len();
        if held.saturating_add(size) > bound.bytes {
            return Ok(Kept::Full(Full::Bytes));
        }
        // A pass renames the file, and what it leaves in the spool counts as well.
        if !within && (held == 0 || held >= RENAME_AT) {
            if bytes_of(&folder)?.saturating_add(size) > bound.bytes {
                return Ok(Kept::Full(Full::Bytes));
            }
            within = true;
        }
        if held >= RENAME_AT {
            match fs::rename(&open, writers_segment(&folder, stamp)) {
                // Renamed, by this writer or by another in between: the file of the name is new.
                Ok(()) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                // A rename that the system refuses now, as while a program that scans files holds
                // the file without the share of deletion, waits for a later write.
                Err(_) => {}
            }
        }
        let wrote = file.write(&frame)?;
        if wrote != frame.len() {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "the frame was written in part",
            ));
        }
        return Ok(Kept::File(
            folder.join(format!("{}.{ENDING}", stamp.text())),
        ));
    }
    Err(unnamed.unwrap_or_else(|| {
        io::Error::other(format!(
            "{} was renamed at each of {OPENS} opens: {misnamed} times between the open and the lock, and {} at its size",
            open.display(),
            OPENS - misnamed
        ))
    }))
}

/// A name for the segment to which a writer renames `open.log` at its size: `<its stamp>.seg`,
/// or `<its stamp>-<n>.seg` where a segment of that name is there, as after an earlier keep of
/// the same hook. A rename replaces a file of its new name, so the name is one that no file has;
/// two writers of one stamp at one moment, which no shim makes, could still meet on it.
fn writers_segment(folder: &Path, stamp: &Stamp) -> PathBuf {
    let text = stamp.text();
    let mut name = folder.join(format!("{text}.{SEGMENT}"));
    let mut n = 0_u64;
    while matches!(name.try_exists(), Ok(true)) {
        n += 1;
        name = folder.join(format!("{text}-{n}.{SEGMENT}"));
    }
    name
}

/// Keeps the frame `frame` of the hook of `stamp` in a segment of its own in `folder`, where another
/// program holds `open.log` now (the module doc, The appended file): the file is created new for its
/// owner alone under the name of a segment with `.new` after it, which no pass reads while the
/// writer holds its lock (a pass takes it once no writer holds it, as one that a writer that
/// stopped left: [`salvaged`]), written whole, closed, and renamed to the segment then, so that no
/// pass takes the segment before its frame is in it. The name is `<its stamp>.seg`, or `<its stamp>-<n>.seg` where a segment of that name is
/// there or a file under its name of writing, as one that a writer stopped inside its write left
/// ([`apart`]). The writer holds the shared lock of the file from its create to its close
/// ([`claimed`]: a pass may take the file before the lock, and the writer makes a new one then),
/// and renames it through its handle before it closes it ([`renamed_apart`]), so that a pass that
/// finds the segment before the close leaves it to the next pass. It waits for no program, and
/// syncs nothing, as a writer of `open.log` does not. A spool that holds the bytes of `bound`
/// keeps nothing.
fn kept_apart(folder: &Path, stamp: &Stamp, frame: &[u8], bound: &Bound) -> io::Result<Kept> {
    let size = u64::try_from(frame.len()).unwrap_or(u64::MAX);
    if bytes_of(folder)?.saturating_add(size) > bound.bytes {
        return Ok(Kept::Full(Full::Bytes));
    }
    for _ in 0..OPENS {
        let (segment, writing, mut file) = apart(folder, stamp)?;
        #[cfg(test)]
        testing::created(&writing);
        if !claimed(&file, &writing)? {
            // A pass took the file between its create and its lock, as one that a writer that
            // stopped left ([`salvaged`]): the writer makes a new one.
            continue;
        }
        #[cfg(test)]
        testing::apart(&writing);
        let written = file
            .write_all(frame)
            .and_then(|()| renamed_apart(&file, &writing, &segment));
        if let Err(error) = written {
            // What was written in part, or did not take the name of its segment, is no hook: the
            // hook is not kept, and the error says why. The file goes before its lock does, so
            // that no pass takes it as one that a writer left.
            let _ = fs::remove_file(&writing);
            drop(file);
            return Err(error);
        }
        #[cfg(test)]
        testing::renamed(&segment);
        // The handle lets go of the shared lock and closes: a pass takes the segment from here on.
        drop(file);
        return Ok(Kept::File(
            folder.join(format!("{}.{ENDING}", stamp.text())),
        ));
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        format!(
            "a pass took the file of the hook {} kept apart between its create and its lock, at each of {OPENS} creates",
            stamp.text()
        ),
    ))
}

/// Takes the shared lock of `file`, created at `writing` and seen by no pass yet, without waiting,
/// and checks that the handle is still the file of that name ([`kept_apart`]): a pass takes a file
/// under its name of writing whose lock no writer holds ([`salvaged`]), as in the instant between
/// its create and its lock. Gives whether the writer holds the file under its name.
fn claimed(file: &Handle, writing: &Path) -> io::Result<bool> {
    if !locked(file, Lock::Shared, false)? {
        return Ok(false);
    }
    match is_named(file, writing) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        named => named,
    }
}

/// Renames `file`, written at `writing`, to `segment` through its handle, which stays open
/// ([`kept_apart`]). A rename that the system refuses is tried again, [`LOCK_TRIES`] times in
/// all with a yield between, as the lock of a segment is; the error of the last try then says
/// that the hook is not kept, and how often the rename was tried.
fn renamed_apart(file: &File, writing: &Path, segment: &Path) -> io::Result<()> {
    let mut last = None;
    for _ in 0..LOCK_TRIES {
        #[cfg(test)]
        let refused = testing::rename();
        #[cfg(not(test))]
        let refused: Option<io::Error> = None;
        match refused.map_or_else(|| renamed_held(file, writing, segment), Err) {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
        std::thread::yield_now();
    }
    let last = last.unwrap_or_else(|| io::Error::other("no rename was tried"));
    Err(io::Error::new(
        last.kind(),
        format!(
            "{} did not take the name {} in {LOCK_TRIES} tries, so its hook is not kept: {last}",
            writing.display(),
            segment.display()
        ),
    ))
}

/// Renames the open file `file` to `segment` through its handle: by `SetFileInformationByHandle`
/// on a handle that holds the right of deletion (`home.rs`, `create_own_to_rename`), which no
/// other open of the file without the share of deletion can refuse, as that open is refused.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "SetFileInformationByHandle, which renames a file through its handle: the standard library renames by name"
)]
fn renamed_held(file: &File, _: &Path, segment: &Path) -> io::Result<()> {
    use std::os::windows::{ffi::OsStrExt as _, io::AsRawHandle as _};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_RENAME_INFO, FileRenameInfo, SetFileInformationByHandle,
    };
    let name: Vec<u16> = std::path::absolute(segment)?
        .as_os_str()
        .encode_wide()
        .collect();
    let length = name.len() * size_of::<u16>();
    let size = size_of::<FILE_RENAME_INFO>() + length;
    let too_long = |_| io::Error::new(io::ErrorKind::InvalidInput, "the name is too long");
    let (length, size_u32) = (
        u32::try_from(length).map_err(too_long)?,
        u32::try_from(size).map_err(too_long)?,
    );
    // Words of eight bytes, so that the record is aligned as it asks; its zeroes leave
    // `ReplaceIfExists` false and `RootDirectory` null.
    let mut buffer = vec![0_u64; size.div_ceil(size_of::<u64>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: the buffer holds the record and the name after it, is aligned for the record, and
    // lives through the call; the handle is the open file of `file`.
    let renamed = unsafe {
        (*info).FileNameLength = length;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            (&raw mut (*info).FileName).cast::<u16>(),
            name.len(),
        );
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            info.cast_const().cast(),
            size_u32,
        )
    };
    if renamed == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Renames the file at `writing` to `segment` by its name, while its writer holds it open: a file
/// held open keeps its handle, and its lock, across a rename.
#[cfg(not(windows))]
fn renamed_held(_: &File, writing: &Path, segment: &Path) -> io::Result<()> {
    fs::rename(writing, segment)
}

/// The name of a segment of a writer that keeps its frame apart ([`kept_apart`]), the name under
/// which it writes it, and the file created new at that name of writing. A name is passed over
/// where a segment of that name is there or a file under its name of writing: only a file that
/// this writer created is removed, or renamed, by it.
fn apart(folder: &Path, stamp: &Stamp) -> io::Result<(PathBuf, PathBuf, Handle)> {
    let text = stamp.text();
    let mut n = 0_u64;
    loop {
        let segment = folder.join(if n == 0 {
            format!("{text}.{SEGMENT}")
        } else {
            format!("{text}-{n}.{SEGMENT}")
        });
        n += 1;
        if matches!(segment.try_exists(), Ok(true)) {
            continue;
        }
        let mut name = segment.clone().into_os_string();
        name.push(".new");
        let writing = PathBuf::from(name);
        match create_own_to_rename(&writing) {
            Ok(file) => return Ok((segment, writing, Handle::new(file))),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// Takes every hook of the spool with `take`, which returns once the batch of the hook is kept, and
/// settles it then. A file that does not read, or whose hook `take` refuses for what it holds, is
/// set aside (the module doc).
///
/// # Errors
///
/// The error that ended the drain before the last hook, with what it did up to there.
pub fn drain(
    home: &Path,
    mut take: impl FnMut(&Spooled, &[u8]) -> io::Result<()>,
) -> Result<Drained, Cut> {
    drain_holding(home, |hook, body| (take(hook, body), ()))
}

/// Takes every hook of the spool as [`drain`] does, with `take` giving beside what became of each
/// hook what it holds of it, which is let go once the hook is settled: the daemon holds the hook
/// in flight so until it is settled (the module doc).
///
/// # Errors
///
/// The error that ended the drain before the last hook, with what it did up to there.
///
/// It sets aside what a take refuses as it came ([`Asides::UNSEARCHED`]), and so does [`drain`]: the
/// daemon drains by [`drain_batched`].
pub fn drain_holding<G>(
    home: &Path,
    mut take: impl FnMut(&Spooled, &[u8]) -> (io::Result<()>, G),
) -> Result<Drained, Cut> {
    drain_batched(
        home,
        1,
        &Asides::UNSEARCHED,
        |hook, body| {
            let (took, holding) = take(hook, body);
            (Taking::Now(took), holding)
        },
        |never: std::convert::Infallible, _: &mut G| match never {},
        |_, _| {},
    )
}

/// What became of a hook that a pass handed ([`drain_batched`]): its outcome now, or what waits
/// for it, `W`, which the pass gives back to learn the outcome once it handed its batch.
pub enum Taking<W> {
    /// The outcome, as `take` of [`drain`] gives it.
    Now(io::Result<()>),
    /// The hook is handed, and its outcome comes later.
    Later(W),
    /// The hook is not handed, as the one that takes it has no room now: the pass waits for the
    /// outcomes of the hooks that it handed before, which makes room, and hands it again, once.
    /// Where nothing was handed before, or the room is not there again, the outcome is the one
    /// that this holds.
    Full(io::Result<()>),
}

/// Takes every hook of the spool as [`drain_holding`] does, in batches: `hand` hands a hook
/// without waiting for what becomes of it, and the pass hands up to `most` hooks in the order of
/// their stamps before it waits for their outcomes, each through `wait`, in the same order (the
/// module doc, The drain), or fewer where the one that takes them has no room for the next
/// ([`Taking::Full`]). Each outcome counts as the outcome of `take` of one hook does, and a
/// hook whose outcome is an error stays or is set aside as it would alone, whatever became of the
/// hooks beside it. An error that ends the pass ends the handing: the outcomes of the hooks handed
/// before it are still waited for and counted, and the hooks after it wait for the next pass.
/// `asides` searches what is set aside, without which it stays in the spool ([`aside`]).
/// `synced` is handed the outcomes of each batch with the stamps of its hooks, and that of each hook whose outcome comes at
/// once, before any of them counts, and may turn a hook taken into an error, which leaves it for
/// a later pass: the daemon waits there until the store is synced through the takes (the module
/// doc, The drain).
///
/// # Errors
///
/// The error that ended the drain before the last hook, with what it did up to there.
pub fn drain_batched<W, G>(
    home: &Path,
    most: usize,
    asides: &Asides<'_>,
    mut hand: impl FnMut(&Spooled, &[u8]) -> (Taking<W>, G),
    mut wait: impl FnMut(W, &mut G) -> io::Result<()>,
    mut synced: impl FnMut(&[Stamp], &mut [io::Result<()>]),
) -> Result<Drained, Cut> {
    let scan = scanned(home, Some(&mut passing))?;
    let mut drained = Drained {
        left: scan.left.clone(),
        ..Drained::default()
    };
    let mut held = Vec::new();
    let mut became = Became::default();
    let mut counts = Counts {
        drained: &mut drained,
        became: &mut became,
        held: &mut held,
        asides,
        synced: &mut synced,
    };
    let ended = take_each(&scan, most, &mut hand, &mut wait, &mut counts);
    let settled = settle_segments(&scan.segments, &became, asides, &mut drained);
    drop(held);
    let tidied = aside::tidied(home, asides, &mut drained);
    match ended.and(settled).and(tidied) {
        Ok(()) => Ok(drained),
        Err(error) => Err(Cut {
            error,
            drained,
            got: Box::new(scan.got),
        }),
    }
}

/// What became of the hooks of segments in a pass or a handing, by their names.
#[derive(Debug, Default)]
struct Became {
    /// Taken.
    taken: BTreeSet<PathBuf>,
    /// Refused for what they hold, to be set aside.
    refused: BTreeSet<PathBuf>,
}

/// What is handed the stamps and the outcomes of a batch before they count ([`drain_batched`]).
type Synced<'a> = dyn FnMut(&[Stamp], &mut [io::Result<()>]) + 'a;

/// Where a pass counts what became of the hooks that it took ([`take_each`]).
struct Counts<'a, G> {
    /// What the pass did.
    drained: &'a mut Drained,
    /// What became of the hooks of segments, until their segments are settled.
    became: &'a mut Became,
    /// What `hand` holds of each hook, until its segment is settled.
    held: &'a mut Vec<G>,
    /// How a hook that is refused is set aside.
    asides: &'a Asides<'a>,
    synced: &'a mut Synced<'a>,
}

/// Takes the hooks of a scan, as [`drain_batched`] does, into `counts`, and gives the error that
/// ended it. A hook of a file is settled at once; what became of a hook of a segment goes into
/// `became`, and what `hand` holds of it into `held`, until its segment is settled.
fn take_each<'a, W, G>(
    scan: &'a Scan,
    most: usize,
    hand: &mut impl FnMut(&Spooled, &[u8]) -> (Taking<W>, G),
    wait: &mut impl FnMut(W, &mut G) -> io::Result<()>,
    counts: &mut Counts<'_, G>,
) -> io::Result<()> {
    for file in &scan.unread {
        aside::file(file, counts.asides, counts.drained);
    }
    let mut batch: Vec<(&'a Spooled, W, G)> = Vec::new();
    let mut ended = Ok(());
    for hook in &scan.hooks {
        if let Err(error) = take_one(hook, most, hand, wait, counts, &mut batch) {
            ended = Err(error);
            break;
        }
    }
    // What was handed before an error that ended the pass counts all the same.
    let rest = waited(&mut batch, wait, counts);
    ended.and(rest)
}

/// Reads `hook` and hands it into `batch`, which is waited for once it holds `most` hooks, or
/// at once where its outcome comes now, as [`take_each`] does.
fn take_one<'a, W, G>(
    hook: &'a Spooled,
    most: usize,
    hand: &mut impl FnMut(&Spooled, &[u8]) -> (Taking<W>, G),
    wait: &mut impl FnMut(W, &mut G) -> io::Result<()>,
    counts: &mut Counts<'_, G>,
    batch: &mut Vec<(&'a Spooled, W, G)>,
) -> io::Result<()> {
    let drained = &mut *counts.drained;
    let became = &mut *counts.became;
    let body = match read_body(hook) {
        Ok(body) => body,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            match hook.place {
                Place::File => aside::file(&hook.file, counts.asides, drained),
                Place::Frame { .. } if counts.asides.open() => {
                    became.refused.insert(hook.file.clone());
                }
                // It stays while nothing can search it.
                Place::Frame { .. } => drained.stay += 1,
            }
            return Ok(());
        }
        // A hook that a drain before this one took and settled is no error.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        // One that the system does not let the drain read now waits for the next pass.
        Err(error) => {
            drained.left.push((hook.file.clone(), error.kind()));
            return Ok(());
        }
    };
    let mut again = true;
    loop {
        match hand(hook, &body) {
            (Taking::Later(waiting), holding) => {
                batch.push((hook, waiting, holding));
                if batch.len() >= most.max(1) {
                    waited(batch, wait, counts)?;
                }
                return Ok(());
            }
            // The hooks handed before make room once their outcomes came.
            (Taking::Full(_), holding) if again && !batch.is_empty() => {
                drop(holding);
                again = false;
                waited(batch, wait, counts)?;
            }
            (Taking::Now(took) | Taking::Full(took), holding) => {
                // The outcomes count in the order of the stamps: those of the batch first.
                let before = waited(batch, wait, counts);
                let mut took = [took];
                (counts.synced)(&[hook.stamp], &mut took);
                let [took] = took;
                let now = outcome(hook, took, holding, counts);
                return before.and(now);
            }
        }
    }
}

/// Waits for the outcome of each hook of `batch`, in its order, hands the outcomes of a batch that
/// holds any to `synced` of `counts` once they all came, and counts each ([`outcome`]), every one
/// of them even where one is an error that ends the pass, which it gives then: the hooks beside it
/// were handed, and what became of each counts.
fn waited<W, G>(
    batch: &mut Vec<(&Spooled, W, G)>,
    wait: &mut impl FnMut(W, &mut G) -> io::Result<()>,
    counts: &mut Counts<'_, G>,
) -> io::Result<()> {
    let mut hooks = Vec::with_capacity(batch.len());
    let mut took = Vec::with_capacity(batch.len());
    for (hook, waiting, mut holding) in batch.drain(..) {
        took.push(wait(waiting, &mut holding));
        hooks.push((hook, holding));
    }
    // Nothing of the batch is settled before the store is synced through its takes.
    if !took.is_empty() {
        let stamps: Vec<Stamp> = hooks.iter().map(|(hook, _)| hook.stamp).collect();
        (counts.synced)(&stamps, &mut took);
    }
    let mut first = None;
    for ((hook, holding), took) in hooks.into_iter().zip(took) {
        if let Err(error) = outcome(hook, took, holding, counts) {
            first.get_or_insert(error);
        }
    }
    first.map_or(Ok(()), Err)
}

/// Counts what became of `hook`, whose outcome is `took`, and of what `hand` holds of it,
/// `holding`: a hook taken is settled, one refused for what it holds is set aside, one that
/// another hands now is left to it, and any other error ends the pass, which it gives.
fn outcome<G>(
    hook: &Spooled,
    took: io::Result<()>,
    holding: G,
    counts: &mut Counts<'_, G>,
) -> io::Result<()> {
    match (took, &hook.place) {
        (Ok(()), Place::File) => {
            remove(&hook.file)?;
            counts.drained.taken += 1;
        }
        (Ok(()), Place::Frame { .. }) => {
            counts.became.taken.insert(hook.file.clone());
        }
        (Err(error), Place::File) if error.kind() == io::ErrorKind::InvalidData => {
            aside::file(&hook.file, counts.asides, counts.drained);
        }
        (Err(error), Place::Frame { .. }) if error.kind() == io::ErrorKind::InvalidData => {
            // It stays while nothing can search it.
            if counts.asides.open() {
                counts.became.refused.insert(hook.file.clone());
            } else {
                counts.drained.stay += 1;
            }
        }
        // Another hands the hook now, and settles it.
        (Err(error), _) if error.kind() == io::ErrorKind::ResourceBusy => {}
        (Err(error), _) => {
            counts.held.push(holding);
            return Err(error);
        }
    }
    match hook.place {
        // Let go once the file is settled, and not before.
        Place::File => drop(holding),
        Place::Frame { .. } => counts.held.push(holding),
    }
    Ok(())
}

/// Settles the segments that a pass or a handing read by what became of their hooks: the hooks
/// refused are set aside, the torn bytes are counted, the hooks left are written into a new segment,
/// synced, and the segment goes (the module doc, The drain). A segment with nothing taken and
/// nothing refused stays as it is, and so does one that another settled meanwhile.
fn settle_segments(
    segments: &[Segment],
    became: &Became,
    asides: &Asides<'_>,
    drained: &mut Drained,
) -> io::Result<()> {
    let mut first = None;
    for segment in segments {
        let gone = |hook: &Spooled| {
            became.taken.contains(&hook.file) || became.refused.contains(&hook.file)
        };
        if !segment.hooks.iter().any(gone) && !segment.hooks.is_empty() {
            continue;
        }
        if let Err(error) = settle_segment(segment, became, asides, drained) {
            first.get_or_insert(error);
        }
    }
    first.map_or(Ok(()), Err)
}

/// Settles one segment ([`settle_segments`]), under the lock of [`SEGMENTS`].
fn settle_segment(
    segment: &Segment,
    became: &Became,
    asides: &Asides<'_>,
    drained: &mut Drained,
) -> io::Result<()> {
    let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
    let bytes = match read_own(&segment.file, SEGMENT_MOST) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let folder = segment.file.parent().unwrap_or(&segment.file);
    let range = |at: u64, length: u64| {
        let from = usize::try_from(at).unwrap_or(usize::MAX).min(bytes.len());
        let to = usize::try_from(at.saturating_add(length))
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        &bytes[from..to]
    };
    let (mut made, mut stay) = (Vec::new(), 0);
    let mut parted = || -> io::Result<Option<usize>> {
        let mut left = Vec::new();
        for hook in &segment.hooks {
            let Place::Frame { at, length, .. } = hook.place else {
                continue;
            };
            if became.taken.contains(&hook.file) {
                continue;
            }
            // A frame refused for what it holds lies aside under the name of its hook, as a file of
            // the form of earlier builds does. One that the next start would take for the frame of a
            // later build has another ending.
            let frame = range(at, length);
            let mut named = hook.file.clone();
            if is_read_since(frame) {
                named.set_extension(REFUSED);
            }
            let named = named.file_name().unwrap_or_default().to_string_lossy();
            let refused = became.refused.contains(&hook.file);
            let aside = if refused {
                aside::set(folder, &named, frame, asides)?
            } else {
                None
            };
            stay += u64::from(refused && aside.is_none());
            match aside {
                Some(aside) => made.push(aside),
                None => left.extend_from_slice(frame),
            }
        }
        let refused = made.len();
        // No hook of it goes, as where nothing refused can be set aside now: it stays as it is.
        if !left.is_empty() && left.len() == bytes.len() {
            return Ok(None);
        }
        if !left.is_empty() {
            let rest = new_segment(folder)?;
            write_own(&rest, &left)?;
            made.push(rest);
        }
        aside::removed(&segment.file)?;
        Ok(Some(refused))
    };
    // The hooks that leave the spool are told, and not the file of the segment. Where a hook cannot be
    // set aside, or the system does not let the segment go now, what was made of it goes again, so that
    // nothing lies there twice and the passes make no copy after the other.
    let parted = parted();
    if parted.is_ok() {
        drained.stay += stay;
    }
    let refused = match parted {
        Ok(Some(refused)) => refused,
        Ok(None) => return Ok(()),
        Err(error) => {
            for file in made {
                let _ = aside::removed(&file);
            }
            return Err(error);
        }
    };
    drained.unread += u64::try_from(refused).unwrap_or(u64::MAX);
    for (_, length) in &segment.torn {
        aside::torn(folder, *length, drained);
    }
    for hook in &segment.hooks {
        if became.taken.contains(&hook.file) {
            drained.taken += 1;
        }
        #[cfg(test)]
        if became.taken.contains(&hook.file) || became.refused.contains(&hook.file) {
            testing::left(&hook.file);
        }
    }
    Ok(())
}

/// What [`hand_until`] asks of the one that hands the hooks of the spool ahead of a hook that ends
/// a turn or a session, or ahead of a read (the module doc, Before a hook that ends a turn or a
/// session, and Before a read).
pub trait Handing<W> {
    /// Whether to read the hook `hook` and hand it, asked before each read of it: a hook that it
    /// leaves as it is, as one that it knows to be of another session, is not read. After a read
    /// that the system refused now, `refused` is its error, and the answer says whether to read the
    /// hook again. An error ends the handing, and the rest waits for a pass.
    ///
    /// # Errors
    ///
    /// What ended the handing, as a budget that ran out.
    fn look(&mut self, hook: &Spooled, refused: Option<&io::Error>) -> io::Result<bool>;

    /// Whether to go on to the segment `segment` of the spool, asked before its lock, and again
    /// with `held` each time that writers held its lock through the asks of the drain, which does
    /// not wait for them (`LOCK_TRIES`), or that the system refused its lock or its read now; and
    /// with `held`, as `segment`, `open.log` each time that the system refused its rename now, as
    /// while another program holds it without the share of deletion, and the folder of a harness each
    /// time that the system did not let the handing into it now, whatever it holds. `Ok(true)` asks
    /// for the lock, the read, the rename or the listing (again), `Ok(false)` passes over it, where
    /// no hook in it has to come before, and an error ends the handing before that segment, and the
    /// rest waits for a pass. So the reads of the segments stop at a budget, and a writer that
    /// stopped inside its write holds the handing no longer than the budget.
    ///
    /// # Errors
    ///
    /// What ended the handing, as a budget that ran out.
    fn segment(&mut self, segment: &Path, held: Held) -> io::Result<bool>;

    /// Gives the hook `hook`, whose body is `body`, to the keeper and returns without waiting for
    /// its batch, or gives `None` for a hook that it leaves as it is, as one of another session or
    /// one that another hands now. An error ends the handing, and the rest waits for a pass.
    ///
    /// # Errors
    ///
    /// What ended the handing, as a keeper that stays busy past a budget.
    fn hand(&mut self, hook: &Spooled, body: &[u8]) -> io::Result<Option<W>>;
}

/// Hands with `handing` the hooks of the spool whose stamps are not later than `last` by their
/// time, in the order of their stamps, and leaves the later ones and the files that do not read by
/// their names to the next drain (the module doc, Before a hook that ends a turn or a session). It
/// renames each `open.log` to a segment first, as a pass does. Two points that the system made
/// within one tick of its timer bear one time, so a hook of the time of `last` is handed. Each hook
/// is read only where `handing` looks at it and asks for it ([`Handing::look`]), and read again
/// after a read that the system refused now only where it asks again. What `handing` gave each
/// hook comes back in the order of the hooks, with the hooks, which stay until the batches are kept
/// ([`Handed::settle`]). A hook whose content does not read is set aside at the settling, and one
/// that a pass took and settled meanwhile is passed over; one that is gone from its place and that
/// [`there`] still finds, as a pass wrote it again under another name, ends the handing, so that
/// no hook still in the spool is passed over. Each segment is read only where `handing` goes on to
/// it ([`Handing::segment`]), and so is `open.log` after a rename that the system refused now;
/// where it ends there, no hook is handed, and every hook waits for a pass. A segment that it leaves stays
/// for a pass with its hooks, and the others are handed.
pub fn hand_until<W>(
    home: &Path,
    last: &Stamp,
    handing: &mut impl Handing<W>,
) -> io::Result<(Handed, Vec<W>)> {
    let scan = scanned(
        home,
        Some(&mut |segment: &Path, held: Held| handing.segment(segment, held)),
    )?;
    let cut = scan.ended.is_some();
    let mut handed = Handed {
        ended: scan.ended,
        got: scan.got,
        ..Handed::default()
    };
    let mut given = Vec::new();
    let before = scan
        .hooks
        .iter()
        .filter(|hook| !cut && hook.stamp.at <= last.at);
    'hooks: for hook in before {
        let mut refused = None;
        let body = loop {
            match handing.look(hook, refused.as_ref()) {
                Ok(true) => {}
                Ok(false) => continue 'hooks,
                Err(error) => {
                    handed.ended = Some(error);
                    break 'hooks;
                }
            }
            match read_body(hook) {
                Ok(body) => break body,
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    handed.unread.push(hook.clone());
                    continue 'hooks;
                }
                // A hook that a pass took and settled is no error. One that a pass wrote again
                // under another name is still in the spool, and is not read from there: the
                // handing ends, and the hook that ends waits behind it for a pass.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    if there(hook) {
                        handed.ended = Some(io::Error::new(
                            io::ErrorKind::NotFound,
                            "a hook of the spool ahead of the end moved while the handing read it",
                        ));
                        break 'hooks;
                    }
                    continue 'hooks;
                }
                // One that the system does not let the daemon read now: `handing` says whether to
                // read it again.
                Err(error) => refused = Some(error),
            }
        };
        match handing.hand(hook, &body) {
            Ok(Some(gave)) => {
                handed.hooks.push(hook.clone());
                given.push(gave);
            }
            Ok(None) => {}
            Err(error) => {
                handed.ended = Some(error);
                break;
            }
        }
    }
    handed.segments = scan.segments;
    Ok((handed, given))
}

/// The hooks of the spool that [`hand_until`] handed over, which stay until [`Handed::settle`] is
/// told what became of each.
#[derive(Debug, Default)]
pub struct Handed {
    /// Each hook handed, in the order in which it was handed.
    hooks: Vec<Spooled>,
    /// The hooks that did not read, set aside at the settling.
    unread: Vec<Spooled>,
    /// The segments that the handing read.
    segments: Vec<Segment>,
    /// What ended the handing before the last hook: the rest waits for a pass.
    ended: Option<io::Error>,
    /// What the system let it have.
    got: Got,
}

impl Handed {
    /// What the system let the handing have.
    #[must_use]
    pub fn got(&self) -> &Got {
        &self.got
    }

    /// The stamps of the hooks handed, in the order in which they were handed.
    pub fn stamps(&self) -> Vec<Stamp> {
        self.hooks.iter().map(|hook| hook.stamp).collect()
    }

    /// Whether the spool held nothing from before the hook: no hook was handed, and nothing is
    /// left to settle.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty() && self.unread.is_empty() && self.ended.is_none()
    }

    /// Whether an error of the hand ended the handing before the last hook from before the stamp,
    /// so that the rest waits for a pass.
    #[must_use]
    pub fn cut(&self) -> bool {
        self.ended.is_some()
    }

    /// Settles the hooks handed once their batches are kept, as [`drain`] settles a hook that it
    /// took: `taken` says what became of each hook, in the order in which it was handed. The hook
    /// taken leaves the spool, one refused for what it holds is set aside by `asides` with those that
    /// did not read, and any other stays for a pass, as does one of which `taken` says nothing. The first
    /// error that left a hook, or that ended the handing, is the answer.
    ///
    /// # Errors
    ///
    /// That error, with what was settled before it.
    pub fn settle(
        self,
        taken: impl IntoIterator<Item = io::Result<()>>,
        asides: &Asides<'_>,
    ) -> io::Result<Drained> {
        let mut drained = Drained::default();
        let mut left = self.ended;
        let mut became = Became::default();
        let mut taken = taken.into_iter();
        for hook in self.hooks {
            let took = taken
                .next()
                .unwrap_or_else(|| Err(io::Error::other("its take said nothing")));
            match (took, &hook.place) {
                (Ok(()), Place::File) => {
                    remove(&hook.file)?;
                    drained.taken += 1;
                }
                (Ok(()), Place::Frame { .. }) => {
                    became.taken.insert(hook.file);
                }
                (Err(error), Place::File) if error.kind() == io::ErrorKind::InvalidData => {
                    aside::file(&hook.file, asides, &mut drained);
                }
                (Err(error), Place::Frame { .. }) if error.kind() == io::ErrorKind::InvalidData => {
                    if asides.open() {
                        became.refused.insert(hook.file);
                    } else {
                        drained.stay += 1;
                    }
                }
                (Err(error), _) => {
                    left.get_or_insert(error);
                }
            }
        }
        for hook in self.unread {
            match hook.place {
                Place::File => aside::file(&hook.file, asides, &mut drained),
                Place::Frame { .. } if asides.open() => {
                    became.refused.insert(hook.file);
                }
                Place::Frame { .. } => drained.stay += 1,
            }
        }
        let touched: Vec<Segment> = self
            .segments
            .into_iter()
            .filter(|segment| {
                segment.hooks.iter().any(|hook| {
                    became.taken.contains(&hook.file) || became.refused.contains(&hook.file)
                })
            })
            .collect();
        settle_segments(&touched, &became, asides, &mut drained)?;
        left.map_or(Ok(drained), Err)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::cell::Cell;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    thread_local! {
        /// How many reads of the spool this thread refuses next, and with which kind of error.
        static REFUSED: Cell<(u32, Option<io::ErrorKind>)> = const { Cell::new((0, None)) };
        /// The reads of the spool that this thread made, refused or not.
        static READS: Cell<u64> = const { Cell::new(0) };
    }

    /// What a test is told of each file of the spool of a home that leaves the spool, on the thread
    /// that removed it or moved it aside, right after.
    type Told = Box<dyn Fn(&Path) + Send>;

    /// The homes whose files a test is told of, with what it is told.
    static LEAVING: Mutex<Vec<(PathBuf, Told)>> = Mutex::new(Vec::new());

    /// Refuses the next `reads` reads of the spool on this thread with an error of `kind`.
    pub(crate) fn refuse_reads(reads: u32, kind: io::ErrorKind) {
        REFUSED.with(|refused| refused.set((reads, Some(kind))));
    }

    /// The reads of the spool that this thread made.
    pub(crate) fn reads() -> u64 {
        READS.with(Cell::get)
    }

    /// Counts a read of the spool on this thread, and gives its error where it is refused.
    pub(super) fn read() -> Option<io::Error> {
        READS.with(|reads| reads.set(reads.get() + 1));
        REFUSED.with(|refused| match refused.get() {
            (left @ 1.., Some(kind)) => {
                refused.set((left - 1, Some(kind)));
                Some(io::Error::new(kind, "the test refuses the read"))
            }
            _ => None,
        })
    }

    /// What a test runs between a writer's open of `open.log` and its lock, given the path.
    pub(crate) type Opening = Box<dyn FnMut(&Path)>;

    thread_local! {
        /// What a test runs on this thread between a writer's open of `open.log` and its lock.
        static OPENED: std::cell::RefCell<Option<Opening>> = const { std::cell::RefCell::new(None) };
    }

    /// Runs `then` on this thread between each open of `open.log` by a writer and its lock, as
    /// the drain may rename and lock the file in between, until [`opening`] is called again.
    pub(crate) fn opening(then: Option<Opening>) {
        OPENED.with(|opened| *opened.borrow_mut() = then);
    }

    /// Runs what a test asked of this thread between an open of `open` and its lock.
    pub(super) fn opened(open: &Path) {
        OPENED.with(|opened| {
            if let Some(then) = opened.borrow_mut().as_mut() {
                then(open);
            }
        });
    }

    thread_local! {
        /// How many opens of `open.log` by a writer this thread refuses next, as held by another
        /// program.
        static HELD: Cell<u32> = const { Cell::new(0) };
        /// What a test runs on this thread once a writer that keeps its frame apart created its
        /// file, before it writes the frame.
        static APART: std::cell::RefCell<Option<Locking>> = const { std::cell::RefCell::new(None) };
    }

    /// Refuses the next `opens` opens of `open.log` by a writer on this thread, as another program
    /// that holds the file does.
    pub(crate) fn hold_opens(opens: u32) {
        HELD.with(|held| held.set(opens));
    }

    /// The error of an open of `open.log` that a test refuses as held, where it does.
    pub(super) fn open() -> Option<io::Error> {
        HELD.with(|held| match held.get() {
            0 => None,
            left => {
                held.set(left - 1);
                Some(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "the test holds open.log",
                ))
            }
        })
    }

    /// Runs `then` on this thread each time that a writer that keeps its frame apart created its
    /// file, given the file, until [`on_apart`] is called again.
    pub(crate) fn on_apart(then: Option<Locking>) {
        APART.with(|apart| *apart.borrow_mut() = then);
    }

    /// Runs what a test asked of this thread once a writer created the file `writing`.
    pub(super) fn apart(writing: &Path) {
        APART.with(|apart| {
            if let Some(then) = apart.borrow_mut().as_mut() {
                then(writing);
            }
        });
    }

    thread_local! {
        /// What a test runs on this thread once a writer that keeps its frame apart renamed its
        /// file to its segment, before it closes it.
        static RENAMED: std::cell::RefCell<Option<Locking>> = const { std::cell::RefCell::new(None) };
        /// How many renames of a file kept apart this thread refuses next, and how many it was
        /// asked for since the count was set.
        static RENAMES: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    }

    /// Runs `then` on this thread each time that a writer that keeps its frame apart renamed its
    /// file to its segment, given the segment, until [`on_renamed`] is called again.
    pub(crate) fn on_renamed(then: Option<Locking>) {
        RENAMED.with(|renamed| *renamed.borrow_mut() = then);
    }

    /// Runs what a test asked of this thread once a writer renamed its file to `segment`.
    pub(super) fn renamed(segment: &Path) {
        RENAMED.with(|renamed| {
            if let Some(then) = renamed.borrow_mut().as_mut() {
                then(segment);
            }
        });
    }

    /// Refuses the next `renames` renames of a file kept apart on this thread, as the system
    /// refuses one, and counts the renames asked from here on.
    pub(crate) fn refuse_renames(renames: u32) {
        RENAMES.with(|counts| counts.set((renames, 0)));
    }

    /// How many renames of a file kept apart were asked on this thread since [`refuse_renames`].
    pub(crate) fn renames_asked() -> u32 {
        RENAMES.with(|counts| counts.get().1)
    }

    /// The error of a rename of a file kept apart that a test refuses, where it does.
    pub(super) fn rename() -> Option<io::Error> {
        RENAMES.with(|counts| {
            let (left, asked) = counts.get();
            counts.set((left.saturating_sub(1), asked + 1));
            (left > 0).then(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the test refuses the rename",
                )
            })
        })
    }

    /// What a test runs on a thread of the drain once the drain took the exclusive lock of a
    /// segment, given the segment.
    pub(crate) type Locking = Box<dyn FnMut(&Path)>;

    thread_local! {
        /// What a test runs on this thread once the drain took the exclusive lock of a segment.
        static LOCKED: std::cell::RefCell<Option<Locking>> = const { std::cell::RefCell::new(None) };
    }

    /// Runs `then` on this thread each time that the drain took the exclusive lock of a segment,
    /// before it reads the segment, until [`on_segment_locked`] is called again.
    pub(crate) fn on_segment_locked(then: Option<Locking>) {
        LOCKED.with(|locked| *locked.borrow_mut() = then);
    }

    /// Runs what a test asked of this thread once the drain took the lock of `segment`.
    pub(super) fn segment_locked(segment: &Path) {
        LOCKED.with(|locked| {
            if let Some(then) = locked.borrow_mut().as_mut() {
                then(segment);
            }
        });
    }

    thread_local! {
        /// What a test runs on this thread once a scan listed the folder of a harness.
        static LISTED: std::cell::RefCell<Option<Locking>> = const { std::cell::RefCell::new(None) };
        /// How many renames of `open.log` by the drain this thread refuses next, and how many it
        /// was asked for since the count was set.
        static SEALS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
    }

    /// Runs `then` on this thread each time that a scan listed the folder of a harness, given the
    /// folder, before the scan reads its files, until [`on_listed`] is called again. A scan that
    /// `then` makes itself does not run it.
    pub(crate) fn on_listed(then: Option<Locking>) {
        LISTED.with(|listed| *listed.borrow_mut() = then);
    }

    /// Runs what a test asked of this thread once a scan listed `folder`.
    pub(super) fn folder_listed(folder: &Path) {
        let Some(mut then) = LISTED.with(|listed| listed.borrow_mut().take()) else {
            return;
        };
        then(folder);
        LISTED.with(|listed| {
            let mut listed = listed.borrow_mut();
            if listed.is_none() {
                *listed = Some(then);
            }
        });
    }

    /// A folder that nobody enters or lists for as long as this stands: without a right of anyone, as one
    /// that another user owns.
    pub(crate) struct Closed(PathBuf);

    /// Closes `folder` to every user. On Windows this process gives up the rights with which an
    /// administrator passes over what the folder denies, as one on a hosted runner may hold them.
    pub(crate) fn closed(folder: &Path) -> Closed {
        #[cfg(windows)]
        {
            crate::daemon::harness::testing::without_the_rights_past_a_folder();
            icacls(folder, ["/deny", "*S-1-1-0:(OI)(CI)F"]);
        }
        #[cfg(unix)]
        rights(folder, 0o000);
        let closed = Closed(folder.to_owned());
        assert!(std::fs::read_dir(folder).is_err(), "nobody lists it");
        closed
    }

    /// Lets nobody enter `folder`, which every listing still shows.
    #[cfg(unix)]
    pub(crate) fn unentered(folder: &Path) -> Closed {
        rights(folder, 0o600);
        let closed = Closed(folder.to_owned());
        assert!(std::fs::read_dir(folder).is_ok(), "it lists");
        assert!(folder.join("none").try_exists().is_err(), "nobody enters");
        closed
    }

    impl Drop for Closed {
        fn drop(&mut self) {
            #[cfg(windows)]
            icacls(&self.0, ["/remove:d", "*S-1-1-0"]);
            #[cfg(unix)]
            rights(&self.0, 0o700);
        }
    }

    /// Changes the list of rights of `folder` as `args` say.
    #[cfg(windows)]
    fn icacls(folder: &Path, args: [&str; 2]) {
        let ran = std::process::Command::new("icacls")
            .arg(folder)
            .args(args)
            .stdout(std::process::Stdio::null())
            .status()
            .expect("icacls runs");
        assert!(ran.success(), "icacls changes the rights of the folder");
    }

    /// Gives `folder` the rights `mode`.
    #[cfg(unix)]
    pub(crate) fn rights(folder: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode))
            .expect("the rights change");
    }

    /// A file that nobody reads for as long as this stands: held by a program without a share of it on
    /// Windows, and without a right to read it on the other systems, as one that another user wrote.
    pub(crate) struct Shut {
        #[cfg(windows)]
        _held: std::fs::File,
        #[cfg(unix)]
        file: PathBuf,
    }

    /// Shuts `file` against every read.
    pub(crate) fn shut(file: &Path) -> Shut {
        #[cfg(windows)]
        let shut = {
            use std::os::windows::fs::OpenOptionsExt as _;
            let mut options = std::fs::OpenOptions::new();
            Shut {
                _held: (options.read(true).share_mode(0).open(file)).expect("the file opens"),
            }
        };
        #[cfg(unix)]
        let shut = {
            use std::os::unix::fs::PermissionsExt as _;
            let none = std::fs::Permissions::from_mode(0o000);
            std::fs::set_permissions(file, none).expect("the rights change");
            Shut {
                file: file.to_owned(),
            }
        };
        assert!(std::fs::read(file).is_err(), "nobody reads it");
        shut
    }

    #[cfg(unix)]
    impl Drop for Shut {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt as _;
            let own = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&self.file, own).expect("the rights change back");
        }
    }

    /// Refuses the next `seals` renames of `open.log` by the drain on this thread, as the system
    /// refuses one, and counts the renames asked from here on.
    pub(crate) fn refuse_seals(seals: u32) {
        SEALS.with(|counts| counts.set((seals, 0)));
    }

    /// How many renames of `open.log` by the drain were asked on this thread since
    /// [`refuse_seals`].
    pub(crate) fn seals_asked() -> u32 {
        SEALS.with(|counts| counts.get().1)
    }

    /// The error of a rename of `open.log` by the drain that a test refuses, where it does.
    pub(super) fn seal() -> Option<io::Error> {
        SEALS.with(|counts| {
            let (left, asked) = counts.get();
            counts.set((left.saturating_sub(1), asked + 1));
            (left > 0).then(|| {
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the test refuses the rename of open.log",
                )
            })
        })
    }

    thread_local! {
        /// What a test runs on this thread once a writer that keeps its frame apart created its
        /// file, before it locks it, and how many such files it created.
        static CREATED: std::cell::RefCell<(Option<Locking>, u32)> =
            const { std::cell::RefCell::new((None, 0)) };
    }

    /// Runs `then` on this thread each time that a writer that keeps its frame apart created its
    /// file, given the file under its name of writing, before it locks it, until [`on_created`] is
    /// called again, and counts those files from here on.
    pub(crate) fn on_created(then: Option<Locking>) {
        CREATED.with(|created| *created.borrow_mut() = (then, 0));
    }

    /// How many files writers that keep their frames apart created on this thread since
    /// [`on_created`].
    pub(crate) fn creates() -> u32 {
        CREATED.with(|created| created.borrow().1)
    }

    /// Runs what a test asked of this thread once a writer created `writing`.
    pub(super) fn created(writing: &Path) {
        let then = CREATED.with(|created| {
            let mut created = created.borrow_mut();
            created.1 += 1;
            created.0.take()
        });
        if let Some(mut then) = then {
            then(writing);
            CREATED.with(|created| {
                let mut created = created.borrow_mut();
                if created.0.is_none() {
                    created.0 = Some(then);
                }
            });
        }
    }

    /// Tells `told` of each file of the spool of `home` that leaves the spool, removed or moved
    /// aside, right after it left, on the thread that moved it, until the watch is dropped.
    pub(crate) fn watch_leaving(home: &Path, told: impl Fn(&Path) + Send + 'static) -> Watch {
        LEAVING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((home.to_path_buf(), Box::new(told)));
        Watch(home.to_path_buf())
    }

    /// The watch of a home of [`watch_leaving`], which ends once dropped.
    pub(crate) struct Watch(PathBuf);

    impl Drop for Watch {
        fn drop(&mut self) {
            LEAVING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|(home, _)| *home != self.0);
        }
    }

    /// Tells the watch of its home that `file` left the spool.
    pub(super) fn left(file: &Path) {
        for (home, told) in LEAVING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            if file.starts_with(home) {
                told(file);
            }
        }
    }
}

/// A name in the folder of the unread `unread` for what is set aside under `name`: that name, or
/// where a file has it, `<stem>-<n>.<ending>`, the first that no file has, so that nothing set
/// aside takes the place of what was set aside before (the module doc, The drain). The caller
/// holds the lock of [`SEGMENTS`], under which every write into the folder of the unread is made.
///
/// # Errors
///
/// The error of the first look for a file of such a name, which ends the search as that of
/// [`new_segment`].
fn unused(unread: &Path, name: &str) -> io::Result<PathBuf> {
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem, Some(ending)),
        _ => (name, None),
    };
    let mut path = unread.join(name);
    let mut n = 0_u64;
    while path.try_exists()? {
        n += 1;
        path = unread.join(match ending {
            Some(ending) => format!("{stem}-{n}.{ending}"),
            None => format!("{stem}-{n}"),
        });
    }
    Ok(path)
}

/// Sets an input of `harness` aside that lies in no file of the spool, as one that waited for the folder of its session
/// (`waits.rs`), and that the log refused for what it holds: beside the hooks that were refused, searched as they are, under a name
/// that no start takes back. It gives the file, or `None` where nothing can search the input now.
///
/// # Errors
///
/// Where the system does not let it be written.
pub fn set_aside(
    home: &Path,
    harness: &str,
    (stamp, note, body): (&Stamp, &Note, &[u8]),
    asides: &Asides<'_>,
) -> io::Result<Option<PathBuf>> {
    let folder = home.join(SPOOL).join(harness);
    let frame = noted(stamp, note, body)?;
    let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
    let name = format!("{}.{REFUSED}", stamp.text());
    aside::set(&folder, &name, &frame, asides)
}

/// Whether `bytes` are one whole frame that this build reads and that the first builds with flags set
/// aside for a bit that they did not know ([`FIRST_FLAGS`]).
fn is_read_since(bytes: &[u8]) -> bool {
    frame_at(bytes).is_some_and(|(_, flags, rest, whole)| {
        whole == bytes.len() && flags & !FIRST_FLAGS != 0 && Note::read(flags, rest).is_some()
    })
}

/// Removes a file of the spool, where it is there.
fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => {
            #[cfg(test)]
            testing::left(file);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs::OpenOptions;
    use std::num::NonZeroUsize;
    use std::process::{Command, Stdio};
    use std::rc::Rc;
    use std::sync::{Arc, Barrier, mpsc};
    use std::thread;
    use std::time::Duration;

    use hive_api::contract::door::{Door, Token};
    use hive_api::server::InstallationFacts;
    use hive_claude::adapter::ClaudeCode;
    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::{NodeId, PersonId, ProjectId};
    use hive_core::time::Timestamp;
    use hive_store::contract::{
        Entry, MemoryReader, MemoryStore, Reader as _, Scope, Store as _, StoreId,
    };
    use hive_store::ingest::{Home as IngestHome, Ingest};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::hub::{Hub, Parts, Request};
    use crate::daemon::stamp::{SEED_BYTES, STAMP};

    const PORT: u16 = 4317;

    /// How long a test waits for a thread that it let go: far past what it takes.
    const WAIT: Duration = Duration::from_secs(60);

    thread_local! {
        /// The listings of folders of the spool that this thread made.
        pub(super) static LISTINGS: Cell<u64> = const { Cell::new(0) };
    }

    /// The listings that `act` makes.
    fn listings_of<R>(act: impl FnOnce() -> R) -> (R, u64) {
        let before = LISTINGS.with(Cell::get);
        let done = act();
        (done, LISTINGS.with(Cell::get) - before)
    }

    /// Keeps a hook within the bound of the shim, and gives its file.
    fn kept(home: &Path, harness: &str, stamp: &Stamp, body: &[u8]) -> PathBuf {
        match keep(home, harness, stamp, body, &BOUND).expect("a hook is kept") {
            Kept::File(file) => file,
            Kept::Full(full) => panic!("the spool is full: {full}"),
        }
    }

    /// A hub of a test over a store in memory, and a reader of that store. Two hubs of one seed
    /// have one node, one person and one project for unfiled work, as two starts of one home do.
    fn hub() -> (Hub<MemoryStore>, MemoryReader) {
        hub_of(0)
    }

    /// A hub of the home of the tests whose own clock and source of randomness differ by `run`, as
    /// those of two starts of one daemon do: only the stamp of a hook gives its events their time
    /// and their ids.
    fn hub_of(run: u64) -> (Hub<MemoryStore>, MemoryReader) {
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let home_clock = SimulatedClock::new(at);
        let home_entropy = SeededEntropy::new(11);
        let made = || draw(&home_clock, &home_entropy).expect("seeded entropy draws");
        let later = i64::try_from(run).expect("a small run") * 3_600_000;
        let clock = Arc::new(SimulatedClock::new(
            Timestamp::from_unix_millis(1_893_484_800_000 + later).expect("a time"),
        ));
        let entropy = Arc::new(SeededEntropy::new(100 + run));
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let store = MemoryStore::new(StoreId::new(made()));
        let reader = store.reader();
        let hub = Hub::new(Parts {
            store,
            ingest: Ingest::new(IngestHome {
                node,
                person,
                unfiled,
            }),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door: Door::new(PORT, token(), Actor::Person { person }, Vec::new()),
            installation: InstallationFacts {
                node,
                person,
                zone: "UTC".to_owned(),
            },
            clock,
            entropy,
            diagnostics: Diagnostics::new().0,
        });
        (hub, reader)
    }

    fn token() -> Token {
        Token::from_bytes([7; 32])
    }

    /// A handing of a test that reads every file before the stamp and hands it through its closure,
    /// and leaves a file that the system does not let it read now to a pass.
    struct Every<F>(F);

    impl<W, F> Handing<W> for Every<F>
    where
        F: FnMut(&Spooled, &[u8]) -> io::Result<Option<W>>,
    {
        fn look(&mut self, _: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
            Ok(refused.is_none())
        }

        fn segment(&mut self, _: &Path, held: Held) -> io::Result<bool> {
            if held != Held::Not {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "the test does not wait for a writer",
                ));
            }
            Ok(true)
        }

        fn hand(&mut self, hook: &Spooled, body: &[u8]) -> io::Result<Option<W>> {
            (self.0)(hook, body)
        }
    }

    /// Posts one stamped hook to the hub, as the socket hands one on, and gives its status.
    fn posted(hub: &mut Hub<MemoryStore>, harness: &str, stamp: &Stamp, body: &[u8]) -> u16 {
        let host = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", token().as_str());
        let stamped = stamp.text();
        let path = format!("/hooks/{harness}");
        hub.handle(&Request {
            method: "POST",
            path: &path,
            query: "",
            headers: &[
                ("Host", &host),
                ("Authorization", &bearer),
                (STAMP, &stamped),
            ],
            body,
        })
        .status
    }

    /// Every event of a store, by its text.
    fn events(reader: &MemoryReader) -> Vec<String> {
        let page = reader
            .read(
                &Scope::All,
                None,
                NonZeroUsize::new(10_000).expect("a limit"),
            )
            .expect("the store reads");
        page.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => Some(stored.text.get().to_owned()),
                _ => None,
            })
            .collect()
    }

    /// The stamp of the n-th hook of a test.
    fn stamp(n: u8) -> Stamp {
        Stamp {
            at: Timestamp::from_unix_millis(1_893_484_800_000 + i64::from(n) * 1000)
                .expect("a time"),
            seed: [n; SEED_BYTES],
        }
    }

    /// The hooks of one session of a test, each with its stamp.
    fn hooks() -> Vec<(Stamp, String)> {
        [
            r#"{"hook_event_name":"SessionStart","session_id":"spooled","cwd":"/work/shop","source":"startup"}"#,
            r#"{"hook_event_name":"SubagentStart","session_id":"spooled","agent_id":"a1","agent_type":"Explore"}"#,
            r#"{"hook_event_name":"SubagentStop","session_id":"spooled","agent_id":"a1"}"#,
        ]
        .into_iter()
        .zip(1..)
        .map(|(body, n)| (stamp(n), body.to_owned()))
        .collect()
    }

    /// The take of a drain into a hub: the hook posted with its stamp, kept where it is answered
    /// 200, and refused for what it holds where it is answered 4xx.
    fn into(hub: &mut Hub<MemoryStore>) -> impl FnMut(&Spooled, &[u8]) -> io::Result<()> + '_ {
        move |hook, body| match posted(hub, &hook.harness, &hook.stamp, body) {
            200 => Ok(()),
            status if (400..500).contains(&status) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the hook was refused with {status}"),
            )),
            status => Err(io::Error::other(format!("the hook was answered {status}"))),
        }
    }

    #[test]
    fn a_hook_taken_from_the_spool_gives_the_events_that_it_gave_when_it_ran() {
        let (mut live, live_events) = hub_of(1);
        for (stamp, body) in hooks() {
            assert_eq!(
                posted(&mut live, "claude-code", &stamp, body.as_bytes()),
                200
            );
        }
        let home = Home::new("spool-same").expect("a home of the test");
        for (stamp, body) in hooks().into_iter().rev() {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let spooled = waiting(home.folder()).expect("the spool reads");
        assert_eq!(
            spooled.iter().map(|hook| hook.stamp).collect::<Vec<_>>(),
            hooks().iter().map(|(stamp, _)| *stamp).collect::<Vec<_>>(),
            "the spool gives its hooks in the order of their stamps"
        );
        let (mut drained_into, drained_events) = hub_of(2);
        let drained = drain(home.folder(), into(&mut drained_into)).expect("the spool drains");
        assert_eq!(
            drained,
            Drained {
                taken: 3,
                unread: 0,
                left: Vec::new(),
                ..Drained::default()
            }
        );
        assert!(
            !events(&live_events).is_empty(),
            "the hooks gave events when they ran"
        );
        assert_eq!(
            events(&drained_events),
            events(&live_events),
            "a hook taken from the spool gives the events that it gave when it ran, under the same ids"
        );
        assert!(
            waiting(home.folder()).expect("the spool reads").is_empty(),
            "a drained hook leaves no file"
        );
    }

    #[test]
    fn a_daemon_that_ends_in_a_drain_takes_the_rest_at_its_next_start_and_writes_nothing_twice() {
        let home = Home::new("spool-ends").expect("a home of the test");
        for (stamp, body) in hooks() {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let (mut daemon, reader) = hub_of(2);
        // The first drain keeps the first hook and ends before it removes its file, as a daemon
        // that ends then does.
        let mut takes = 0;
        let mut take = into(&mut daemon);
        let ended = drain(home.folder(), |hook, body| {
            takes += 1;
            take(hook, body)?;
            Err(io::Error::other("the daemon ends"))
        });
        assert!(ended.is_err(), "the drain ends with the daemon");
        assert_eq!(
            takes, 1,
            "the drain stops at the hook that it could not finish"
        );
        assert_eq!(waiting(home.folder()).expect("the spool reads").len(), 3);
        let once = events(&reader);
        let drained = drain(home.folder(), take).expect("the next start drains the rest");
        assert_eq!(
            drained,
            Drained {
                taken: 3,
                unread: 0,
                left: Vec::new(),
                ..Drained::default()
            }
        );
        let all = events(&reader);
        assert!(all.starts_with(&once), "the events of the first take stay");
        let (mut fresh, fresh_reader) = hub_of(3);
        for (stamp, body) in hooks() {
            assert_eq!(
                posted(&mut fresh, "claude-code", &stamp, body.as_bytes()),
                200
            );
        }
        assert_eq!(
            all,
            events(&fresh_reader),
            "the hook taken twice is written once: the log holds what one take of each hook writes"
        );
    }

    #[test]
    fn a_file_that_does_not_read_is_moved_aside_and_said_once() {
        let home = Home::new("spool-unread").expect("a home of the test");
        let (kept_stamp, body) = hooks().remove(0);
        kept(home.folder(), "claude-code", &kept_stamp, body.as_bytes());
        let folder = home.folder().join(SPOOL).join("claude-code");
        fs::write(folder.join("no-stamp.hook"), b"{}").expect("a file of no stamp");
        let refused = stamp(2);
        kept(home.folder(), "claude-code", &refused, b"not json");
        fs::write(folder.join("half.hook.new"), b"{").expect("a file under its name of writing");
        let (mut daemon, _) = hub();
        let mut take = into(&mut daemon);
        let mut refusing = |hook: &Spooled, body: &[u8]| {
            if hook.stamp == refused {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "it does not read",
                ));
            }
            take(hook, body)
        };
        let first = drain(home.folder(), &mut refusing).expect("the spool drains");
        assert_eq!(
            first,
            Drained {
                taken: 1,
                unread: 2,
                left: Vec::new(),
                ..Drained::default()
            },
            "a file of no stamp and a hook refused for what it holds are moved aside"
        );
        let unread: Vec<String> = fs::read_dir(folder.join(UNREAD))
            .expect("the folder of the unread")
            .map(|file| {
                file.expect("a file")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(unread.len(), 2, "both lie in unread/: {unread:?}");
        let second = drain(home.folder(), &mut refusing).expect("the spool drains again");
        assert_eq!(
            second,
            Drained::default(),
            "a file moved aside is said once and never taken again"
        );
        assert!(
            folder.join("half.hook.new").exists(),
            "a file under its name of writing is left to its writer"
        );
        assert!(
            keep(home.folder(), "../out", &kept_stamp, b"{}", &BOUND).is_err(),
            "a harness names one folder of the spool"
        );
    }

    /// A drain that a take ends, as on a keeper that is busy, gives with its error what it did up
    /// to there: the file before it that the system did not let it read is among what it left,
    /// and the file after it was not reached (the review of #365, N3).
    #[test]
    fn a_drain_that_a_take_ends_gives_what_it_left_with_its_error() {
        let home = Home::new("spool-cut").expect("a home of the test");
        let files: Vec<PathBuf> = (1..=3)
            .map(|n| kept(home.folder(), "claude-code", &stamp(n), b"{}"))
            .collect();
        let mut takes = Vec::new();
        // The first read of the drain, that of the first file, is refused now.
        testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let cut = drain(home.folder(), |hook, _| {
            takes.push(hook.file.clone());
            Err(io::Error::other("the hub answered 503"))
        })
        .expect_err("the take of the second file ends the drain");
        assert_eq!(takes, files[1..2], "the drain ends at the second file");
        assert_eq!(cut.error.to_string(), "the hub answered 503");
        assert_eq!(
            cut.drained,
            Drained {
                taken: 0,
                unread: 0,
                left: vec![(files[0].clone(), io::ErrorKind::WouldBlock)],
                ..Drained::default()
            },
            "the file that did not read is among what the drain left"
        );
        assert_eq!(
            waiting(home.folder()).expect("the spool reads").len(),
            3,
            "every file stays for a pass"
        );
    }

    /// The bytes of the frame of a hook of the stamp `stamp` and the body `body`.
    fn frame_of(stamp: &Stamp, body: &[u8]) -> u64 {
        framed(stamp, NO_FLAGS, body).expect("a frame").len() as u64
    }

    /// Closes `file`, the handle of a writer that holds the lock of a file of the spool, and leaves
    /// the file as a writer that stopped leaves it: held by no lock. The handle lets go of the lock
    /// before the close ([`Handle`]), so that a child process that another test of this process
    /// starts at this moment, and that holds a copy of the handle from its fork to its exec, keeps
    /// no lock of the file.
    fn let_go(file: Handle) {
        drop(file);
    }

    /// The stamps of the hooks that the spool of `home` holds, in their order.
    fn held(home: &Path) -> Vec<Stamp> {
        waiting(home)
            .expect("the spool reads")
            .into_iter()
            .map(|hook| hook.stamp)
            .collect()
    }

    /// The segments of the drain in `folder`, `d<n>.seg`, found by listing, sorted: the drain never
    /// gives a name twice in a process, so a test does not know their numbers.
    fn segments_of_the_drain(folder: &Path) -> Vec<PathBuf> {
        names(folder)
            .into_iter()
            .filter(|name| name.starts_with('d') && name.ends_with(&format!(".{SEGMENT}")))
            .map(|name| folder.join(name))
            .collect()
    }

    /// The one segment of the drain in `folder` ([`segments_of_the_drain`]).
    fn segment_of_the_drain(folder: &Path) -> PathBuf {
        match segments_of_the_drain(folder).as_slice() {
            [one] => one.clone(),
            other => panic!(
                "one segment of the drain in {}: {other:?}",
                folder.display()
            ),
        }
    }

    /// The names of the files of `folder`, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("the folder lists")
            .map(|file| {
                file.expect("a file")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    /// The stamps of the whole frames of the file `file`.
    fn stamps_in(file: &Path) -> Vec<Stamp> {
        frames_of(&fs::read(file).expect("the file reads"))
            .0
            .into_iter()
            .map(|frame| frame.stamp)
            .collect()
    }

    #[test]
    fn a_spool_at_its_most_bytes_refuses_the_next_input_and_one_larger_than_the_bound() {
        let home = Home::new("spool-bytes").expect("a home of the test");
        let two = Bound {
            bytes: frame_of(&stamp(1), b"{}") + frame_of(&stamp(2), b"{}"),
        };
        for n in 1..=2 {
            let done = keep(home.folder(), "claude-code", &stamp(n), b"{}", &two);
            assert!(matches!(done, Ok(Kept::File(_))), "{n}: {done:?}");
        }
        let refused = keep(home.folder(), "claude-code", &stamp(3), b"{}", &two);
        assert_eq!(
            refused.ok(),
            Some(Kept::Full(Full::Bytes)),
            "a spool that holds the bytes of the bound keeps nothing more"
        );
        assert_eq!(held(home.folder()), [stamp(1), stamp(2)]);
        let other = keep(home.folder(), "other-harness", &stamp(3), b"{}", &two);
        assert!(
            matches!(other, Ok(Kept::File(_))),
            "the bound holds the spool of one harness: {other:?}"
        );
        let larger = keep(
            home.folder(),
            "third-harness",
            &stamp(4),
            &[b'x'; 256],
            &two,
        );
        assert_eq!(
            larger.ok(),
            Some(Kept::Full(Full::Bytes)),
            "an input larger than the bound is refused, in an empty spool too"
        );
        assert!(
            !home.folder().join(SPOOL).join("third-harness").exists(),
            "a refused input writes nothing"
        );
    }

    #[test]
    fn a_drain_makes_room_again() {
        let home = Home::new("spool-room").expect("a home of the test");
        let three = Bound {
            bytes: hooks()
                .iter()
                .map(|(stamp, body)| frame_of(stamp, body.as_bytes()))
                .sum(),
        };
        for (stamp, body) in hooks() {
            let done = keep(
                home.folder(),
                "claude-code",
                &stamp,
                body.as_bytes(),
                &three,
            );
            assert!(matches!(done, Ok(Kept::File(_))), "{done:?}");
        }
        let full = keep(home.folder(), "claude-code", &stamp(9), b"{}", &three);
        assert_eq!(full.ok(), Some(Kept::Full(Full::Bytes)));
        let (mut daemon, _) = hub();
        let drained = drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert_eq!(drained.taken, 3);
        let room = keep(home.folder(), "claude-code", &stamp(9), b"{}", &three);
        assert!(
            matches!(room, Ok(Kept::File(_))),
            "the drain made room: {room:?}"
        );
    }

    /// A writer renames `open.log` to `<its stamp>.seg` once it finds the file at its size, and
    /// writes into a new `open.log`, which it creates for its user alone as it did the first. Held
    /// by the means of the tests as well: every listing of a folder of the spool passes `listed`,
    /// which counts them, and a keep lists the folder once where the file is new and where it renames
    /// it, where the bytes of the harness meet the bound, and nowhere else.
    #[test]
    fn a_writer_renames_open_log_at_its_size_and_lists_the_folder_there_and_where_it_is_new() {
        let home = Home::new("spool-rename").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let large = vec![b'x'; usize::try_from(RENAME_AT).expect("a size")];
        let (small, big) = (frame_of(&stamp(1), b"{}"), frame_of(&stamp(1), &large));
        // Room for twelve small hooks and two large ones, and not a byte more.
        let bound = Bound {
            bytes: 12 * small + 2 * big - 1,
        };
        let keeps = |n: u8, body: &[u8]| {
            listings_of(|| keep(home.folder(), "claude-code", &stamp(n), body, &bound))
        };
        for n in 1..=10 {
            let (done, listings) = keeps(n, b"{}");
            assert!(matches!(done, Ok(Kept::File(_))), "{n}: {done:?}");
            let new = u64::from(n == 1);
            assert_eq!(listings, new, "a keep below the size lists no folder");
        }
        let (done, listings) = keeps(11, &large);
        assert!(
            matches!(done, Ok(Kept::File(_))) && listings == 0,
            "{done:?}"
        );
        let (done, listings) = keeps(12, b"{}");
        assert_eq!(
            (done.ok(), listings),
            (
                Some(Kept::File(
                    folder.join(format!("{}.{ENDING}", stamp(12).text()))
                )),
                1
            ),
            "the keep that finds the file at its size lists the folder once"
        );
        let segment = folder.join(format!("{}.{SEGMENT}", stamp(12).text()));
        assert_eq!(names(&folder), [segment_name(&segment), OPEN.to_owned()]);
        for file in [&segment, &folder.join(OPEN)] {
            crate::daemon::home::testing::is_owners_alone(file);
        }
        assert_eq!(
            stamps_in(&segment),
            (1..=11).map(stamp).collect::<Vec<_>>(),
            "the segment holds what the file held"
        );
        assert_eq!(
            stamps_in(&folder.join(OPEN)),
            [stamp(12)],
            "the writer writes into a new file"
        );
        let (done, listings) = keeps(13, &large);
        assert!(
            matches!(done, Ok(Kept::File(_))) && listings == 0,
            "{done:?}"
        );
        let (done, listings) = keeps(14, b"{}");
        assert_eq!(
            (done.ok(), listings),
            (Some(Kept::Full(Full::Bytes)), 1),
            "at the next rename the files of the harness hold the bound"
        );
        assert_eq!(
            stamps_in(&folder.join(OPEN)),
            [stamp(12), stamp(13)],
            "a full spool renames nothing and writes nothing"
        );
        let drained = drain(home.folder(), |_, _| Ok(())).expect("the spool drains");
        assert_eq!((drained.taken, drained.unread), (13, 0));
        assert!(held(home.folder()).is_empty());
    }

    /// A writer that finds `open.log` at its size renames it to a name that no segment has: a hook
    /// kept again under the stamp of an earlier rename, as the shim keeps again a hook that it
    /// could not hand over, leaves the segment of that rename as it is, since a rename replaces a
    /// file of its new name.
    #[test]
    fn a_writer_that_renames_at_the_size_never_takes_the_name_of_a_segment_that_is_there() {
        let home = Home::new("spool-renamed-again").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let large = vec![b'x'; usize::try_from(RENAME_AT).expect("a size")];
        for (n, body) in [(1, &large[..]), (2, b"{}"), (3, &large[..]), (2, b"{}")] {
            let done = keep(home.folder(), "claude-code", &stamp(n), body, &BOUND);
            assert!(matches!(done, Ok(Kept::File(_))), "{n}: {done:?}");
        }
        let (first, again) = (
            folder.join(format!("{}.{SEGMENT}", stamp(2).text())),
            folder.join(format!("{}-1.{SEGMENT}", stamp(2).text())),
        );
        assert_eq!(
            names(&folder),
            [segment_name(&again), segment_name(&first), OPEN.to_owned()]
        );
        assert_eq!(stamps_in(&first), [stamp(1)], "the first segment stays");
        assert_eq!(stamps_in(&again), [stamp(2), stamp(3)]);
        assert_eq!(stamps_in(&folder.join(OPEN)), [stamp(2)]);
    }

    /// The name of the file `file`.
    fn segment_name(file: &Path) -> String {
        file.file_name()
            .expect("a file")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn the_check_of_a_frame_is_crc32c() {
        assert_eq!(
            crc32c(b"123456789"),
            0xE306_9283,
            "the check value of CRC-32C"
        );
        assert_eq!(crc32c(b""), 0);
    }

    #[test]
    fn a_frame_gives_back_its_stamp_its_flags_and_its_body_and_a_changed_byte_tears_it() {
        let body = br#"{"a":1}"#;
        let frame = framed(&stamp(1), 0x5a, body).expect("a frame");
        assert_eq!(frame[..MARK.len()], MARK);
        assert_eq!(
            frames_of(&frame),
            (
                vec![Frame {
                    at: 0,
                    length: frame.len() as u64,
                    stamp: stamp(1),
                    flags: 0x5a,
                    note: None,
                }],
                Vec::new()
            )
        );
        assert_eq!(
            frame_at(&frame).map(|(_, _, read, _)| read),
            Some(&body[..])
        );
        // The length, the length of the stamp, a byte of the body, and the check.
        for at in [MARK.len(), MARK.len() + 4, frame.len() - 6, frame.len() - 1] {
            let mut changed = frame.clone();
            changed[at] ^= 1;
            assert_eq!(
                frames_of(&changed),
                (Vec::new(), vec![(0, frame.len() as u64)]),
                "a byte changed at {at} tears the frame"
            );
        }
        assert_eq!(
            framed(&stamp(1), NO_FLAGS, &vec![b'x'; SPOOLED_MOST + 1])
                .map_err(|error| error.kind())
                .err(),
            Some(io::ErrorKind::InvalidInput),
            "a body past the bound of the input of a hook makes no frame"
        );
    }

    /// A frame whose check fails in the middle of a segment, and a frame cut short at its end, are
    /// torn: their bytes are counted once and kept nowhere, and the frames after the torn one are
    /// taken.
    #[test]
    fn a_torn_tail_and_a_torn_middle_frame_are_counted_and_not_kept_and_the_frames_after_them_taken()
     {
        let home = Home::new("spool-torn").expect("a home of the test");
        for (stamp, body) in hooks() {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let folder = home.folder().join(SPOOL).join("claude-code");
        let open = folder.join(OPEN);
        let mut bytes = fs::read(&open).expect("the file of the spool");
        let (frames, _) = frames_of(&bytes);
        let middle = &frames[1];
        let to = usize::try_from(middle.at + middle.length).expect("an offset");
        bytes[to - 6] ^= 0xff;
        let tail = framed(&stamp(4), NO_FLAGS, b"{}").expect("a frame");
        let tail = &tail[..tail.len() / 2];
        bytes.extend_from_slice(tail);
        fs::write(&open, &bytes).expect("the file is written over");
        let (mut daemon, _) = hub();
        let mut take = into(&mut daemon);
        let mut taken = Vec::new();
        let drained = drain(home.folder(), |hook, body| {
            taken.push(hook.stamp);
            take(hook, body)
        })
        .expect("the spool drains");
        let gone = aside::Gone {
            torn: 2,
            torn_bytes: middle.length + tail.len() as u64,
            ..aside::Gone::default()
        };
        assert_eq!(
            (drained.taken, drained.unread, drained.gone),
            (2, 0, gone),
            "the two whole frames are taken, and the two torn ranges counted"
        );
        assert_eq!(taken, [stamp(1), stamp(3)], "the frame after the torn one");
        assert!(names(&folder).is_empty(), "the segment went");
        assert_eq!(aside::Gone::read(&folder), gone, "the count holds both");
        assert_eq!(
            drain(home.folder(), &mut take).expect("the spool drains again"),
            Drained::default(),
            "torn bytes are said once"
        );
    }

    /// The drain reads the files of the form of earlier builds, one for each hook, beside the
    /// frames, in the order of the stamps, and removes each once its hook is taken.
    #[test]
    fn a_file_of_the_form_of_earlier_builds_is_drained() {
        let home = Home::new("spool-earlier").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let mut all = hooks().into_iter();
        let (first, body) = all.next().expect("a hook");
        make_own_folder(home.folder()).expect("the home");
        make_own_folder(&home.folder().join(SPOOL)).expect("the spool");
        make_own_folder(&folder).expect("the folder of the harness");
        let file = folder.join(format!("{}.{ENDING}", first.text()));
        write_own(&file, body.as_bytes()).expect("a file of the earlier form");
        for (stamp, body) in all {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let spooled = waiting(home.folder()).expect("the spool reads");
        assert_eq!(
            spooled.iter().map(|hook| hook.stamp).collect::<Vec<_>>(),
            hooks().iter().map(|(stamp, _)| *stamp).collect::<Vec<_>>()
        );
        assert_eq!(spooled[0].file, file);
        assert_eq!(read(&spooled[0]).expect("the file reads"), body.as_bytes());
        let (mut daemon, _) = hub();
        assert_eq!(
            drain(home.folder(), into(&mut daemon)).expect("the spool drains"),
            Drained {
                taken: 3,
                unread: 0,
                left: Vec::new(),
                ..Drained::default()
            }
        );
        assert!(names(&folder).is_empty(), "{:?}", names(&folder));
    }

    /// The handing ahead of an end reads the hooks before its stamp from a file of the earlier
    /// form, from a segment that a writer renamed, and from `open.log`, which it renames first. Its
    /// settling writes the hook of a segment that it did not take into a new segment, where the
    /// hook is still there.
    #[test]
    fn the_handing_of_an_end_reads_the_hooks_of_its_session_from_segments() {
        let home = Home::new("spool-segments").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        make_own_folder(home.folder()).expect("the home");
        make_own_folder(&home.folder().join(SPOOL)).expect("the spool");
        make_own_folder(&folder).expect("the folder of the harness");
        write_own(&folder.join(format!("{}.{ENDING}", stamp(1).text())), b"{}")
            .expect("a file of the earlier form");
        let large = vec![b'x'; usize::try_from(RENAME_AT).expect("a size")];
        kept(home.folder(), "claude-code", &stamp(2), &large);
        kept(home.folder(), "claude-code", &stamp(3), b"{}");
        kept(home.folder(), "claude-code", &stamp(4), b"{}");
        let renamed = format!("{}.{SEGMENT}", stamp(3).text());
        assert_eq!(
            names(&folder),
            [
                format!("{}.{ENDING}", stamp(1).text()),
                renamed,
                OPEN.to_owned()
            ]
        );
        let before = waiting(home.folder()).expect("the spool reads");
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(3),
            &mut Every(|hook: &Spooled, body: &[u8]| Ok(Some((hook.stamp, body.len())))),
        )
        .expect("the spool hands");
        assert_eq!(
            given,
            [(stamp(1), 2), (stamp(2), large.len()), (stamp(3), 2)],
            "the hooks up to the stamp, from a file, a segment and the file that every writer appends to"
        );
        assert!(
            !folder.join(OPEN).exists(),
            "the handing renamed open.log first"
        );
        let settled = handed
            .settle([Ok(()), Ok(()), Ok(())], &Asides::UNSEARCHED)
            .expect("the hooks settle");
        assert_eq!((settled.taken, settled.unread), (3, 0));
        assert_eq!(held(home.folder()), [stamp(4)], "the later hook waits");
        let left = names(&folder);
        assert!(
            matches!(left.as_slice(), [one] if one.starts_with('d') && one.ends_with(&format!(".{SEGMENT}"))),
            "the hook left is written into a new segment, and the segments that held the hooks taken go: {left:?}"
        );
        let there_now: Vec<bool> = before.iter().map(there).collect();
        assert_eq!(
            there_now,
            [false, false, false, true],
            "the hooks taken are not there, and the hook written again is"
        );
    }

    /// A writer appends under the shared lock of `open.log`, with other writers; the drain's
    /// exclusive lock is refused while a writer holds the shared one, and waits for every writer
    /// to let go; and a writer waits for the exclusive lock in turn. On Windows the lock is that of
    /// one byte far past the end: a lock of the whole file would refuse the writes under it.
    #[test]
    fn the_writers_write_under_the_shared_lock_and_the_exclusive_lock_waits_for_them() {
        let home = Home::new("spool-locks").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        make_own_folder(home.folder()).expect("the home");
        make_own_folder(&home.folder().join(SPOOL)).expect("the spool");
        make_own_folder(&folder).expect("the folder of the harness");
        let open = folder.join(OPEN);
        let mut one = opened_to_append(&open).expect("a writer opens the file");
        let mut two = opened_to_append(&open).expect("another writer opens it");
        assert!(locked(&one, Lock::Shared, true).expect("a writer locks"));
        assert!(
            locked(&two, Lock::Shared, false).expect("another writer locks"),
            "writers hold the shared lock together"
        );
        let frame = |n: u8| framed(&stamp(n), NO_FLAGS, b"{}").expect("a frame");
        one.write_all(&frame(1))
            .expect("a writer writes under the shared lock");
        two.write_all(&frame(2))
            .expect("another writer writes under it");
        let drain_of = || {
            Handle::new(
                OpenOptions::new()
                    .read(true)
                    .append(true)
                    .open(&open)
                    .expect("the drain opens the file"),
            )
        };
        assert!(
            !locked(&drain_of(), Lock::Exclusive, false).expect("the drain asks"),
            "the exclusive lock is refused while a writer holds the shared one"
        );
        let (took, taking) = mpsc::channel();
        let waiter = {
            let (file, open) = (drain_of(), open.clone());
            thread::spawn(move || {
                let taken = locked(&file, Lock::Exclusive, true).expect("the drain locks");
                let _ = took.send((taken, fs::read(&open).expect("the drain reads")));
                file
            })
        };
        drop(one);
        two.write_all(&frame(3))
            .expect("a writer that holds the shared lock writes on");
        assert!(
            matches!(taking.try_recv(), Err(mpsc::TryRecvError::Empty)),
            "the exclusive lock waits while a writer holds the shared one"
        );
        drop(two);
        let (taken, read) = taking
            .recv_timeout(WAIT)
            .expect("the exclusive lock is taken once the writers let go");
        assert!(taken);
        assert_eq!(
            frames_of(&read).0.len(),
            3,
            "the drain reads every frame written under the shared lock"
        );
        let exclusive = waiter.join().expect("the waiter ends");
        let writer = opened_to_append(&open).expect("a writer opens the file");
        assert!(
            !locked(&writer, Lock::Shared, false).expect("a writer asks"),
            "a writer waits for the exclusive lock of the drain"
        );
        // The handle of the drain lets go of its lock before it closes, so a child process that
        // another test of this process starts at this moment keeps no lock of the file.
        drop(exclusive);
        assert!(
            locked(&writer, Lock::Shared, false).expect("a writer asks"),
            "a writer takes the shared lock once the drain lets go"
        );
    }

    /// A pass that finds a writer inside its write in the file that it renamed does not wait for it
    /// (the review of #463, L2): it leaves the segment to the next pass, and says so in what it left,
    /// and the next pass reads the frame that the writer wrote after the rename. A writer that
    /// stopped inside its write so holds no pass.
    #[test]
    fn a_pass_leaves_a_segment_that_a_writer_holds_to_the_next_pass_and_waits_for_no_writer() {
        let home = Home::new("spool-held").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let open = folder.join(OPEN);
        let mut writer = opened_to_append(&open).expect("a writer opens the file");
        assert!(locked(&writer, Lock::Shared, true).expect("the writer locks"));
        assert!(is_named(&writer, &open).expect("the name of the file"));
        let (drained, draining) = mpsc::channel();
        let pass = {
            let home = home.folder().to_owned();
            thread::spawn(move || {
                let mut taken = Vec::new();
                let done = drain(&home, |hook, _| {
                    taken.push(hook.stamp);
                    Ok(())
                });
                let _ = drained.send((done.map_err(|cut| cut.error.kind()), taken));
            })
        };
        // A channel timeout, far past what a pass takes: only a pass that waits for the writer
        // reaches it.
        let (first, taken) = draining
            .recv_timeout(WAIT)
            .expect("the pass ends while the writer holds its lock");
        pass.join().expect("the pass ends");
        let segment = segment_of_the_drain(&folder);
        assert_eq!(
            first,
            Ok(Drained {
                taken: 0,
                unread: 0,
                left: vec![(segment, io::ErrorKind::WouldBlock)],
                ..Drained::default()
            }),
            "the pass leaves the segment that the writer holds, and says it"
        );
        assert!(taken.is_empty(), "the pass reads no hook of that segment");
        writer
            .write_all(&framed(&stamp(2), NO_FLAGS, b"{}").expect("a frame"))
            .expect("the writer writes under its lock");
        let_go(writer);
        let mut taken = Vec::new();
        let second = drain(home.folder(), |hook, _| {
            taken.push(hook.stamp);
            Ok(())
        })
        .expect("the next pass drains");
        assert_eq!(second.taken, 2);
        assert_eq!(
            taken,
            [stamp(1), stamp(2)],
            "the next pass reads the frame that the writer wrote after the rename"
        );
        assert!(held(home.folder()).is_empty(), "no frame is left behind");
    }

    /// A writer that opened `open.log` before the drain renamed it, and takes its lock after the
    /// drain took the exclusive lock of the segment, read it and let go, fails its check of the
    /// name and writes into the new `open.log`: no byte is written into a segment once its reader
    /// had its lock.
    #[test]
    fn a_writer_that_opened_open_log_before_a_rename_and_locks_after_the_drain_writes_to_the_new_file()
     {
        let home = Home::new("spool-renamed").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let read = Rc::new(RefCell::new(Vec::new()));
        let mut first = true;
        testing::opening(Some(Box::new({
            let (folder, read) = (folder.clone(), Rc::clone(&read));
            move |_: &Path| {
                if !std::mem::take(&mut first) {
                    return;
                }
                // The drain renames the file that the writer opened, takes the exclusive lock of
                // the segment, reads it whole and lets go.
                assert_eq!(sealed(&folder), None);
                let file = segment_of_the_drain(&folder);
                let Ok(Locked::Held(held)) = lock_of(&file, &mut passing) else {
                    panic!("the drain takes the exclusive lock of the segment");
                };
                let segment =
                    segment("claude-code", &file, Some(held)).expect("the drain reads the segment");
                read.borrow_mut()
                    .extend(segment.hooks.iter().map(|hook| hook.stamp));
            }
        })));
        let second = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        testing::opening(None);
        assert!(matches!(second, Ok(Kept::File(_))), "{second:?}");
        assert_eq!(*read.borrow(), [stamp(1)], "the drain read the hook before");
        assert_eq!(
            stamps_in(&segment_of_the_drain(&folder)),
            [stamp(1)],
            "no byte is written into the segment once its reader had its lock"
        );
        assert_eq!(
            stamps_in(&folder.join(OPEN)),
            [stamp(2)],
            "the writer writes into the new file"
        );
    }

    /// A writer that finds the file that it opened under the exclusive lock of the drain, which
    /// renamed it, opens the new `open.log` at once and writes there, while the drain still holds
    /// its lock: it does not wait for the drain to read the file, and so does not fall into step
    /// with the passes.
    #[test]
    fn a_writer_that_finds_its_file_under_the_drains_lock_opens_the_new_file_at_once() {
        let home = Home::new("spool-held").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let (hold, held) = mpsc::channel::<Handle>();
        let (answer, answered) = mpsc::channel();
        let writer = thread::spawn({
            let (home, folder) = (home.folder().to_path_buf(), folder.clone());
            move || {
                let mut first = true;
                testing::opening(Some(Box::new(move |_: &Path| {
                    if !std::mem::take(&mut first) {
                        return;
                    }
                    // The drain renames the file that the writer opened, and takes the exclusive
                    // lock of the segment, which it holds while it reads.
                    assert_eq!(sealed(&folder), None);
                    let segment = Handle::new(
                        OpenOptions::new()
                            .read(true)
                            .append(true)
                            .open(segment_of_the_drain(&folder))
                            .expect("the drain opens the segment"),
                    );
                    assert!(locked(&segment, Lock::Exclusive, true).expect("the drain locks"));
                    hold.send(segment).expect("the test holds the lock");
                })));
                let kept = keep(&home, "claude-code", &stamp(2), b"{}", &BOUND);
                testing::opening(None);
                let _ = answer.send(kept);
            }
        });
        let lock = held.recv_timeout(WAIT).expect("the drain holds the lock");
        let second = answered.recv_timeout(WAIT);
        drop(lock);
        writer.join().expect("the writer ends");
        let second = second.expect("the writer keeps its hook while the drain holds the lock");
        assert!(matches!(second, Ok(Kept::File(_))), "{second:?}");
        assert_eq!(stamps_in(&segment_of_the_drain(&folder)), [stamp(1)]);
        assert_eq!(stamps_in(&folder.join(OPEN)), [stamp(2)]);
    }

    /// A pass leaves an `open.log` that holds nothing, as one that a writer has just made and is
    /// about to write to: the writer's handle is still the file of the name after the pass, and
    /// the next pass takes its frame.
    #[test]
    fn a_pass_leaves_an_open_log_that_holds_nothing_to_the_writer_that_made_it() {
        let home = Home::new("spool-made").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        for made in [
            home.folder().to_path_buf(),
            home.folder().join(SPOOL),
            folder.clone(),
        ] {
            make_own_folder(&made).expect("the folder is made");
        }
        let open = folder.join(OPEN);
        let mut writer = append_own(&open).expect("a writer makes the file");
        let drained = drain(home.folder(), |_, _| Ok(())).expect("a pass");
        assert_eq!(drained, Drained::default());
        assert!(
            is_named(&writer, &open).expect("the name of the handle"),
            "the file that the writer made is still open.log after the pass"
        );
        writer
            .write_all(&framed(&stamp(1), NO_FLAGS, b"{}").expect("a frame"))
            .expect("the writer writes");
        drop(writer);
        let drained = drain(home.folder(), |_, _| Ok(())).expect("a pass");
        assert_eq!((drained.taken, drained.unread), (1, 0));
        assert!(names(&folder).is_empty(), "{:?}", names(&folder));
    }

    /// A program that scans files and holds `open.log` without the share of deletion makes the
    /// rename of a pass fail: the pass leaves the file for the next pass and says it, and a writer
    /// that finds the file at its size writes into it all the same.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_holder_without_the_share_of_deletion_makes_the_pass_leave_the_file() {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// The shares of reading and of writing, and not that of deletion.
        const READ_AND_WRITE: u32 = 1 | 2;
        let home = Home::new("spool-held").expect("a home of the test");
        let large = vec![b'x'; usize::try_from(RENAME_AT).expect("a size")];
        kept(home.folder(), "claude-code", &stamp(1), &large);
        let open = home.folder().join(SPOOL).join("claude-code").join(OPEN);
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(READ_AND_WRITE)
            .open(&open)
            .expect("the file is held");
        kept(home.folder(), "claude-code", &stamp(2), b"{}");
        assert_eq!(
            stamps_in(&open),
            [stamp(1), stamp(2)],
            "a writer that may not rename the file at its size writes into it"
        );
        let first = drain(home.folder(), |_, _| Ok(())).expect("a pass");
        assert_eq!((first.taken, first.unread), (0, 0));
        assert_eq!(
            first
                .left
                .iter()
                .map(|(file, _)| file.clone())
                .collect::<Vec<_>>(),
            core::slice::from_ref(&open),
            "the pass says the file that it left"
        );
        assert_eq!(held(home.folder()), [stamp(1), stamp(2)], "the hooks stay");
        drop(holder);
        let second = drain(home.folder(), |_, _| Ok(())).expect("the next pass");
        assert_eq!((second.taken, second.left.len()), (2, 0));
    }

    /// The variable that gives a child of the property test its number, its count of hooks and its
    /// home: `<number>:<count>:<home>`.
    const APPENDER: &str = "HIVE_SPOOL_APPENDER";

    /// The name of [`appender`] among the tests of the executable.
    const APPENDER_TEST: &str = "daemon::spool::tests::appender";

    /// The hook `n` of the child `child` of the property test: its stamp, and its body, which one
    /// time in eight is large, so that the writers rename `open.log` at its size beside the passes.
    fn appended(child: u8, n: u16) -> (Stamp, Vec<u8>) {
        let [high, low] = n.to_be_bytes();
        let mut seed = [0; SEED_BYTES];
        seed[..3].copy_from_slice(&[child, high, low]);
        let stamp = Stamp {
            at: Timestamp::from_unix_millis(1_893_484_800_000 + i64::from(n)).expect("a time"),
            seed,
        };
        let pad = if (u32::from(child) * 7 + u32::from(n) * 13) % 8 == 0 {
            96 * 1024
        } else {
            64 + usize::from(n % 128)
        };
        let body = format!(r#"{{"child":{child},"n":{n},"pad":"{}"}}"#, "x".repeat(pad));
        (stamp, body.into_bytes())
    }

    /// The child of the property test, which keeps its hooks one after another: nothing where the
    /// test did not start it.
    #[test]
    #[ignore = "a child of the property test of the spool, which that test starts"]
    fn appender() {
        let Some(given) = std::env::var_os(APPENDER) else {
            return;
        };
        let given = given.to_string_lossy().into_owned();
        let mut parts = given.splitn(3, ':');
        let (Some(child), Some(count), Some(home)) = (
            parts.next().and_then(|child| child.parse::<u8>().ok()),
            parts.next().and_then(|count| count.parse::<u16>().ok()),
            parts.next(),
        ) else {
            panic!("{APPENDER} is {given}, where it is <number>:<count>:<home>");
        };
        let mut out = std::io::stdout().lock();
        for n in 0..count {
            let (stamp, body) = appended(child, n);
            let kept = keep(Path::new(home), "claude-code", &stamp, &body, &BOUND);
            assert!(matches!(kept, Ok(Kept::File(_))), "{n}: {kept:?}");
            writeln!(out, "{KEPT} {n}").expect("the line goes to the test");
            out.flush().expect("the line goes to the test");
        }
    }

    /// The line that a child of the property test writes once it kept a hook.
    const KEPT: &str = "kept";

    /// How many hooks the children keep between two passes of the property test, in turn: the
    /// passes come at moments drawn from what the children do, and not back to back, as the passes
    /// of the daemon come on a tick and at the ends of turns. A drain that renamed `open.log` as
    /// fast as it can would rename it between the open and the lock of each writer whose open the
    /// system takes longer over than a pass, as a program that scans files makes it.
    const GAPS: [usize; 8] = [1, 5, 2, 9, 1, 3, 7, 2];

    /// Several processes append to the spool of one harness while passes of the drain rename and
    /// read it, and each frame is taken once: none lost, none twice, none torn.
    #[test]
    fn several_processes_append_while_passes_rename_and_read_and_every_frame_is_taken_once() {
        const CHILDREN: u8 = 4;
        const COUNT: u16 = 250;
        let home = Home::new("spool-appenders").expect("a home of the test");
        let executable = std::env::current_exe().expect("the path of the test executable");
        let (said, kept) = mpsc::channel::<()>();
        let children: Vec<std::process::Child> = (0..CHILDREN)
            .map(|child| {
                let mut started = Command::new(&executable)
                    .args([APPENDER_TEST, "--exact", "--ignored", "--nocapture"])
                    .env(
                        APPENDER,
                        format!("{child}:{COUNT}:{}", home.folder().display()),
                    )
                    // A child writes its profile of coverage into the home, which the test removes.
                    .env("LLVM_PROFILE_FILE", home.folder().join("child-%p.profraw"))
                    .stdout(Stdio::piped())
                    .spawn()
                    .expect("a child starts");
                let lines = std::io::BufReader::new(started.stdout.take().expect("its output"));
                let said = said.clone();
                thread::spawn(move || {
                    use std::io::BufRead as _;
                    for line in lines.lines().map_while(Result::ok) {
                        if line.starts_with(KEPT) && said.send(()).is_err() {
                            break;
                        }
                    }
                });
                started
            })
            .collect();
        drop(said);
        let mut taken = Vec::new();
        for gap in GAPS.iter().cycle() {
            // A pass after the last child ended, and its output with it, takes what is left.
            let ended = (0..*gap).any(|_| kept.recv().is_err());
            let drained = drain(home.folder(), |hook, body| {
                let (child, n) = (
                    hook.stamp.seed[0],
                    u16::from_be_bytes([hook.stamp.seed[1], hook.stamp.seed[2]]),
                );
                assert_eq!(
                    (hook.stamp, body.to_vec()),
                    appended(child, n),
                    "a frame holds the hook of its stamp"
                );
                taken.push(hook.stamp);
                Ok(())
            })
            .expect("a pass");
            assert_eq!(
                drained.unread, 0,
                "no frame is torn: a pass reads a segment once its writers let go"
            );
            if ended {
                break;
            }
        }
        for mut child in children {
            assert!(
                child.wait().expect("the child ended").success(),
                "a child keeps every hook"
            );
        }
        let mut expected: Vec<Stamp> = (0..CHILDREN)
            .flat_map(|child| (0..COUNT).map(move |n| appended(child, n).0))
            .collect();
        let order = |one: &Stamp, other: &Stamp| (one.at, one.seed).cmp(&(other.at, other.seed));
        expected.sort_by(order);
        taken.sort_by(order);
        assert_eq!(
            taken.len(),
            expected.len(),
            "each frame is taken once, and none is lost"
        );
        assert!(taken == expected, "the frames taken are those written");
        assert!(held(home.folder()).is_empty());
    }
    /// Before a hook that ends a turn or a session, the daemon hands the hooks of the spool whose
    /// stamps are not later than its stamp by their time, in the order of their stamps, a hook of
    /// the same time among them whatever its seed, and leaves the later ones and the files that do
    /// not read by their names. The files of the hooks handed stay until they are settled, which
    /// removes those taken, moves aside one refused for what it holds, leaves one whose take failed
    /// otherwise, and writes the hooks of a segment that it left into a new segment.
    #[test]
    fn the_hooks_handed_until_a_stamp_are_those_from_before_it_and_their_files_go_once_settled() {
        let home = Home::new("spool-until").expect("a home of the test");
        for n in [3, 1, 4, 2] {
            kept(home.folder(), "claude-code", &stamp(n), b"{}");
        }
        let same_time = Stamp {
            seed: [9; SEED_BYTES],
            ..stamp(2)
        };
        kept(home.folder(), "claude-code", &same_time, b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        fs::write(folder.join("left.txt"), b"{}").expect("a file is written");
        let listed = || -> Vec<Stamp> {
            waiting(home.folder())
                .expect("the spool lists")
                .into_iter()
                .map(|hook| hook.stamp)
                .collect()
        };
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(2),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
        )
        .expect("the spool hands");
        assert_eq!(
            given,
            [stamp(1), stamp(2), same_time],
            "the hooks up to the time of the stamp, in the order of the stamps"
        );
        assert_eq!(
            listed(),
            [stamp(1), stamp(2), same_time, stamp(3), stamp(4)],
            "the files of the hooks handed stay until they are settled"
        );
        let settled = handed.settle(
            [
                Ok(()),
                Err(io::Error::other("the hub answered 503")),
                Err(io::Error::new(io::ErrorKind::InvalidData, "refused")),
            ],
            &Asides::UNSEARCHED,
        );
        assert!(
            settled
                .as_ref()
                .is_err_and(|error| error.to_string().contains("503")),
            "a take that failed but for what its hook holds is said: {settled:?}"
        );
        assert_eq!(
            listed(),
            [stamp(2), stamp(3), stamp(4)],
            "the hook taken goes, the one whose take failed stays for a pass, and the later hooks wait"
        );
        let unread: Vec<String> = fs::read_dir(folder.join(UNREAD))
            .expect("the folder of the unread")
            .map(|file| {
                file.expect("a file")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(unread.len(), 1, "{unread:?}");
        let aside = fs::read(folder.join(UNREAD).join(&unread[0])).expect("the frame set aside");
        assert_eq!(
            frames_of(&aside)
                .0
                .iter()
                .map(|frame| frame.stamp)
                .collect::<Vec<_>>(),
            [same_time],
            "the frame of the hook refused for what it holds moves aside: {unread:?}"
        );
        assert!(
            folder.join("left.txt").exists(),
            "a file that does not read is left to the passes of the drain"
        );
        let (none, given) = hand_until(
            home.folder(),
            &stamp(0),
            &mut Every(|_: &Spooled, _: &[u8]| Ok(Some(()))),
        )
        .expect("the spool hands");
        assert!(none.is_empty() && given.is_empty(), "nothing before");
        let (busy, given) = hand_until(
            home.folder(),
            &stamp(4),
            &mut Every(|hook: &Spooled, _: &[u8]| {
                if hook.stamp == stamp(3) {
                    Err(io::Error::other("the hub answered 503"))
                } else {
                    Ok(Some(hook.stamp))
                }
            }),
        )
        .expect("the spool hands");
        assert_eq!(given, [stamp(2)], "a hand that fails ends the handing");
        assert!(busy.cut(), "the handing was cut");
        let settled = busy.settle([Ok(())], &Asides::UNSEARCHED);
        assert!(
            settled
                .as_ref()
                .is_err_and(|error| error.to_string().contains("503")),
            "the error that ended the handing is said: {settled:?}"
        );
        assert_eq!(listed(), [stamp(3), stamp(4)], "the rest waits for a pass");
    }

    /// A file that the system does not let the drain read now, as while a program that scans files
    /// holds it, stays in place and is said in what the pass did: the next pass takes it once it
    /// reads. A handing ahead of a hook that ends a turn that does not ask to read it again leaves
    /// it as it is. Only a file whose content does not read is moved aside.
    #[test]
    fn a_read_that_the_system_refuses_now_leaves_the_file_for_the_next_pass() {
        let home = Home::new("spool-refused").expect("a home of the test");
        let (mut daemon, _) = hub();
        let mut files = Vec::new();
        for (stamp, body) in hooks() {
            files.push(kept(home.folder(), "claude-code", &stamp, body.as_bytes()));
        }
        let unread = home.folder().join(SPOOL).join("claude-code").join(UNREAD);
        testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(1),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
        )
        .expect("the spool hands");
        assert!(
            handed.is_empty() && given.is_empty(),
            "a handing that does not ask to read it again leaves a file that it may not read now"
        );
        drop(handed.settle(Vec::new(), &Asides::UNSEARCHED));
        assert!(!unread.exists(), "nothing is moved aside");
        testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let first = drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert_eq!(
            (first.taken, first.unread, first.left.clone()),
            (2, 0, vec![(files[0].clone(), io::ErrorKind::WouldBlock)]),
            "the pass leaves the file that it may not read now, and takes the rest"
        );
        assert!(
            held(home.folder()) == [stamp(1)] && !unread.exists(),
            "the hook stays"
        );
        let second = drain(home.folder(), into(&mut daemon)).expect("the spool drains again");
        assert_eq!(
            (second.taken, second.unread, second.left.len()),
            (1, 0, 0),
            "the next pass takes it"
        );
        assert!(
            waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty()),
            "every hook was taken"
        );
        let other = kept(home.folder(), "claude-code", &stamp(9), b"{}");
        testing::refuse_reads(1, io::ErrorKind::InvalidData);
        let third = drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert_eq!(
            (third.taken, third.unread),
            (0, 1),
            "a file whose content does not read is moved aside"
        );
        assert!(!held(home.folder()).contains(&stamp(9)) && unread.exists());
        assert_eq!(
            other,
            home.folder()
                .join(SPOOL)
                .join("claude-code")
                .join(format!("{}.{ENDING}", stamp(9).text()))
        );
    }

    /// What is left beside the spool once every hook of a harness is taken: nothing but the folder
    /// of the unread, where something was set aside.
    #[test]
    fn a_drained_spool_leaves_no_file_in_the_folder_of_its_harness() {
        let home = Home::new("spool-empty").expect("a home of the test");
        for (stamp, body) in hooks() {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let (mut daemon, _) = hub();
        drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert!(
            names(&home.folder().join(SPOOL).join("claude-code")).is_empty(),
            "no segment and no open.log stay"
        );
    }

    /// The body of the n-th hook of a test whose bodies all have one length, so that the frames of
    /// two hooks of a test lie at the same offsets of their segments.
    fn even(n: u8) -> Vec<u8> {
        format!(r#"{{"n":{n}}}"#).into_bytes()
    }

    /// A pass inside its takes while a handing settles the two segments that both read, each
    /// written again without the hook that the handing took (the review of #463, F1): the drain
    /// gives no name twice, so the pass reads no hook under the stamp of another and removes no
    /// file but one that it read, and every hook that neither took stays in the spool.
    #[test]
    fn a_pass_inside_its_takes_while_a_handing_settles_two_segments_loses_no_hook() {
        let home = Home::new("spool-reused").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        for n in 1..=3 {
            kept(home.folder(), "claude-code", &stamp(n), &even(n));
        }
        assert_eq!(sealed(&folder), None);
        for n in 4..=6 {
            kept(home.folder(), "claude-code", &stamp(n), &even(n));
        }
        assert_eq!(sealed(&folder), None);
        assert_eq!(segments_of_the_drain(&folder).len(), 2);
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(6),
            &mut Every(|hook: &Spooled, _: &[u8]| {
                Ok([stamp(1), stamp(4)]
                    .contains(&hook.stamp)
                    .then_some(hook.stamp))
            }),
        )
        .expect("the spool hands");
        assert_eq!(given, [stamp(1), stamp(4)], "one hook of each segment");
        let mut handed = Some(handed);
        let mut read = Vec::new();
        let drained = drain(home.folder(), |hook, body| {
            read.push((hook.stamp, body.to_vec()));
            if let Some(handed) = handed.take() {
                let settled = handed
                    .settle([Ok(()), Ok(())], &Asides::UNSEARCHED)
                    .expect("the handing settles");
                assert_eq!(settled.taken, 2, "the handing settles both segments");
            }
            Ok(())
        })
        .expect("the pass drains");
        for (stamp, body) in &read {
            assert_eq!(
                *body,
                even(stamp.seed[0]),
                "the pass reads each hook under its own stamp: {read:?}"
            );
        }
        assert_eq!(
            held(home.folder()),
            [stamp(2), stamp(3), stamp(5), stamp(6)],
            "every hook that neither took stays in the spool: {drained:?}"
        );
    }

    /// A hook read from its place, where the frame of another hook lies now, reads as settled
    /// meanwhile, and never gives the body of that other hook (the review of #463, F1).
    #[test]
    fn a_frame_of_another_hook_at_the_place_of_a_hook_reads_as_settled_meanwhile() {
        let home = Home::new("spool-place").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), &even(1));
        let hook = waiting(home.folder()).expect("the spool reads").remove(0);
        fs::write(
            home.folder().join(SPOOL).join("claude-code").join(OPEN),
            framed(&stamp(2), NO_FLAGS, &even(2)).expect("a frame"),
        )
        .expect("the frame of another hook takes its place");
        assert_eq!(
            read(&hook).map_err(|error| error.kind()),
            Err(io::ErrorKind::NotFound)
        );
    }

    /// A frame whose flags hold a bit that this build does not know ([`KNOWN_FLAGS`]) is refused
    /// for what it holds: a pass sets it aside under the name of its hook and hands it to no keeper,
    /// and hands the frames before and after it. Each bit that this build does not know is tried,
    /// so that a frame of a later build that wrote a bit of its own is never handed on.
    #[test]
    fn a_frame_with_a_flag_that_this_build_does_not_know_is_set_aside_and_those_around_it_handed() {
        let home = Home::new("spool-flags").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let unknown: Vec<u8> = (0..8)
            .map(|bit| 1_u8 << bit)
            .filter(|bit| KNOWN_FLAGS | bit != KNOWN_FLAGS)
            .collect();
        assert!(
            !unknown.is_empty(),
            "a bit of the flags that this build does not know"
        );
        kept(home.folder(), "claude-code", &stamp(1), &even(1));
        let mut set_aside = Vec::new();
        let mut writer = OpenOptions::new()
            .append(true)
            .open(folder.join(OPEN))
            .expect("open.log opens to append");
        for (n, bit) in (2_u8..).zip(&unknown) {
            let frame = framed(&stamp(n), *bit, &even(n)).expect("a frame");
            writer
                .write_all(&frame)
                .expect("a frame with a flag that this build does not know");
            set_aside.push((format!("masked-{}.{ENDING}", stamp(n).text()), frame));
        }
        drop(writer);
        let last = 2 + u8::try_from(unknown.len()).expect("a count of bits");
        kept(home.folder(), "claude-code", &stamp(last), &even(last));
        let mut handed = Vec::new();
        let drained = drain(home.folder(), |hook, body| {
            handed.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the pass drains");
        assert_eq!(
            handed,
            [(stamp(1), even(1)), (stamp(last), even(last))],
            "the frames before and after those with a flag that this build does not know are handed, and those are not"
        );
        assert_eq!(
            (drained.taken, drained.unread),
            (2, u64::try_from(unknown.len()).expect("a count of bits"))
        );
        set_aside.sort();
        let unread = folder.join(UNREAD);
        let aside: Vec<(String, Vec<u8>)> = names(&unread)
            .into_iter()
            .map(|name| {
                let bytes = fs::read(unread.join(&name)).expect("a file set aside");
                (name, bytes)
            })
            .collect();
        assert_eq!(
            aside, set_aside,
            "each lies aside under the name of its hook"
        );
        assert!(
            waiting(home.folder()).expect("the spool reads").is_empty(),
            "the spool holds none of them"
        );
    }

    /// What the frame of a hook says beside its body reads back as it was kept (the module doc, The
    /// appended file): the rule that closed its point, the version that it stated, the wait of the
    /// shim, all and none, each beside the body that it was kept with, which is handed as it was
    /// given. A note that says nothing makes the frame of earlier builds, whose flags are
    /// [`NO_FLAGS`].
    #[test]
    fn a_note_of_the_frame_reads_back_beside_its_body() {
        let home = Home::new("spool-note").expect("a home of the test");
        let note = |closed: Option<&str>, stated: Option<&str>| Note {
            closed: closed.map(str::to_owned),
            stated: stated.map(str::to_owned),
            ..Note::default()
        };
        let waited = |note: Note, millis: u64| Note {
            waited: Some(hive_core::time::Duration::from_millis(millis).expect("a wait")),
            ..note
        };
        let notes = [
            note(None, None),
            note(Some("no-push-to-main"), None),
            note(None, Some("2.1.300")),
            note(Some("prüfung-der-wabe"), Some("2.1.300")),
            waited(note(None, None), 0),
            waited(note(Some("no-push-to-main"), Some("2.1.300")), 251),
            Note {
                let_go: Some("ends-with-tests".to_owned()),
                ..waited(note(None, Some("2.1.300")), 251)
            },
            Note {
                process: Some(Named::None),
                ..Note::default()
            },
            Note {
                process: Some(Named::One(
                    Process {
                        id: u32::MAX,
                        made: u64::MAX,
                    },
                    Some(Uuid::from_u128(u128::MAX)),
                )),
                ..waited(note(Some("no-push-to-main"), Some("2.1.300")), 251)
            },
        ];
        for (n, note) in (1_u8..).zip(&notes) {
            match keep_noted(
                home.folder(),
                "claude-code",
                &stamp(n),
                note,
                &even(n),
                &BOUND,
            )
            .expect("a hook is kept")
            {
                Kept::File(_) => {}
                Kept::Full(full) => panic!("the spool is full: {full}"),
            }
        }
        assert_eq!(
            waiting(home.folder())
                .expect("the spool reads")
                .into_iter()
                .map(|hook| hook.note)
                .collect::<Vec<_>>(),
            notes,
            "the spool says the note of each hook that waits"
        );
        let mut handed = Vec::new();
        let drained = drain(home.folder(), |hook, body| {
            handed.push((hook.stamp, hook.note.clone(), body.to_vec()));
            Ok(())
        })
        .expect("the pass drains");
        let kept: Vec<(Stamp, Note, Vec<u8>)> = (1_u8..)
            .zip(&notes)
            .map(|(n, note)| (stamp(n), note.clone(), even(n)))
            .collect();
        assert_eq!(
            handed, kept,
            "each hook is handed with its note and its body"
        );
        assert_eq!((drained.taken, drained.unread), (9, 0));
        assert_eq!(
            noted(&stamp(1), &Note::default(), &even(1)).expect("a frame"),
            framed(&stamp(1), NO_FLAGS, &even(1)).expect("a frame"),
            "a note that says nothing makes the frame of earlier builds"
        );
        let flags =
            |note: &Note| frames_of(&noted(&stamp(1), note, &even(1)).expect("a frame")).0[0].flags;
        assert_eq!(
            notes.iter().map(flags).collect::<Vec<_>>(),
            [
                NO_FLAGS,
                CLOSED,
                STATED,
                CLOSED | STATED,
                WAITED,
                CLOSED | STATED | WAITED,
                STATED | WAITED | LET_GO,
                PROCESS,
                CLOSED | STATED | WAITED | PROCESS
            ]
        );
        for wrong in [
            "",
            "007",
            "+7",
            "-7",
            "7 ",
            "7.5",
            "ms",
            "99999999999999999999",
        ] {
            let mut rest = vec![u8::try_from(wrong.len()).expect("a field's length")];
            rest.extend_from_slice(wrong.as_bytes());
            rest.extend_from_slice(b"{}");
            assert_eq!(Note::read(WAITED, &rest), None, "{wrong:?} is no wait");
        }
        for wrong in [
            "None",
            "none ",
            "41",
            "41 ",
            " 7",
            "041 7",
            "41 07",
            "+41 7",
            "41  7",
            "41 7 7",
            "41 7 ",
            "41 7 0000000000000000000000000000000b",
            "41 7 00000000-0000-0000-0000-00000000000B",
            "41 7 00000000-0000-0000-0000-00000000000b ",
            "4294967296 7",
            "41 18446744073709551616",
        ] {
            let mut rest = vec![u8::try_from(wrong.len()).expect("a field's length")];
            rest.extend_from_slice(wrong.as_bytes());
            rest.extend_from_slice(b"{}");
            assert_eq!(Note::read(PROCESS, &rest), None, "{wrong:?} is no process");
        }
    }

    /// A frame whose field does not read is refused for what it holds, as one with a flag that this
    /// build does not know (the module doc, The appended file): a field that runs past the frame,
    /// an empty one, one that is no UTF-8, and a second field that runs past the frame after a
    /// first that reads. A pass sets each aside under the name of its hook and hands it to no
    /// keeper, and hands the frames before and after them.
    #[test]
    fn a_frame_whose_field_does_not_read_is_set_aside_and_those_around_it_handed() {
        let home = Home::new("spool-fields").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let unreadable: [(u8, &[u8]); 4] = [
            (CLOSED, b""),
            (CLOSED, b"\x00{}"),
            (STATED, b"\x02\xff\xfe{}"),
            (CLOSED | STATED, b"\x01r\x09{}"),
        ];
        kept(home.folder(), "claude-code", &stamp(1), &even(1));
        let mut set_aside = Vec::new();
        let mut writer = OpenOptions::new()
            .append(true)
            .open(folder.join(OPEN))
            .expect("open.log opens to append");
        for (n, (flags, rest)) in (2_u8..).zip(unreadable) {
            let frame = framed(&stamp(n), flags, rest).expect("a frame");
            assert_eq!(
                frames_of(&frame).0[0].note,
                None,
                "the field of {rest:?} does not read"
            );
            writer
                .write_all(&frame)
                .expect("a frame whose field does not read");
            set_aside.push((format!("masked-{}.{ENDING}", stamp(n).text()), frame));
        }
        drop(writer);
        kept(home.folder(), "claude-code", &stamp(6), &even(6));
        let mut handed = Vec::new();
        let drained = drain(home.folder(), |hook, body| {
            handed.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the pass drains");
        assert_eq!(
            handed,
            [(stamp(1), even(1)), (stamp(6), even(6))],
            "the frames before and after those whose field does not read are handed, and those are not"
        );
        assert_eq!((drained.taken, drained.unread), (2, 4));
        set_aside.sort();
        let unread = folder.join(UNREAD);
        let aside: Vec<(String, Vec<u8>)> = names(&unread)
            .into_iter()
            .map(|name| {
                let bytes = fs::read(unread.join(&name)).expect("a file set aside");
                (name, bytes)
            })
            .collect();
        assert_eq!(
            aside, set_aside,
            "each lies aside under the name of its hook"
        );
    }

    /// A field of a note holds from one byte to [`FIELD_MOST`]: a frame of the longest fields and
    /// the longest body reads, and a note with an empty field or a longer one makes no frame and
    /// keeps nothing.
    #[test]
    fn a_field_of_a_note_holds_from_one_byte_to_the_most() {
        let home = Home::new("spool-field-most").expect("a home of the test");
        let longest = Note {
            closed: Some("r".repeat(FIELD_MOST)),
            stated: Some("9".repeat(FIELD_MOST)),
            ..Note::default()
        };
        let body = vec![b'x'; SPOOLED_MOST];
        let frame = noted(&stamp(1), &longest, &body).expect("a frame of the longest fields");
        let (frames, torn) = frames_of(&frame);
        assert!(torn.is_empty(), "the frame is whole");
        assert_eq!(frames[0].note.as_ref(), Some(&longest));
        assert_eq!(
            frame_at(&frame).and_then(|(_, flags, rest, _)| Note::read(flags, rest)),
            Some((longest, &body[..]))
        );
        for (closed, stated) in [
            (Some(String::new()), None),
            (None, Some(String::new())),
            (Some("r".repeat(FIELD_MOST + 1)), None),
            (None, Some("9".repeat(FIELD_MOST + 1))),
        ] {
            let note = Note {
                closed,
                stated,
                ..Note::default()
            };
            assert_eq!(
                noted(&stamp(1), &note, b"{}")
                    .map_err(|error| error.kind())
                    .err(),
                Some(io::ErrorKind::InvalidInput),
                "{note:?} makes no frame"
            );
            assert_eq!(
                keep_noted(
                    home.folder(),
                    "claude-code",
                    &stamp(1),
                    &note,
                    b"{}",
                    &BOUND
                )
                .map_err(|error| error.kind())
                .err(),
                Some(io::ErrorKind::InvalidInput),
                "{note:?} is not kept"
            );
        }
        assert!(
            waiting(home.folder()).expect("the spool reads").is_empty(),
            "the spool holds nothing"
        );
    }

    /// A field holds no control character (the review of #583, F1). The mark holds three, so a
    /// field of 215 bytes, whose length is the first byte of the mark, cannot go on with the rest
    /// of the mark and hide a frame of another stamp, which a cut after it would read: no note
    /// with such a field makes a frame or is kept, a field with any other control character
    /// neither, and a frame made by hand with one is set aside, never handed.
    #[test]
    fn a_field_holds_no_control_character_and_so_never_a_mark() {
        let home = Home::new("spool-field-mark").expect("a home of the test");
        // The text of the field goes on with the rest of the mark; as bytes made by hand it then
        // holds the rest of a whole frame of another stamp.
        let mut crafted = MARK[1..].to_vec();
        crafted.resize(usize::from(MARK[0]), b'x');
        let crafted = String::from_utf8(crafted).expect("the crafted field is UTF-8");
        let hidden = framed(&stamp(9), NO_FLAGS, br#"{"m":25}"#).expect("a frame");
        let mut hiding = MARK[1..].to_vec();
        hiding.extend_from_slice(&hidden[MARK.len()..]);
        hiding.resize(usize::from(MARK[0]), b'x');
        for closed in [
            crafted.clone(),
            "no\tpush".to_owned(),
            "line\nbreak".to_owned(),
            "bell\u{7}".to_owned(),
            "next\u{85}line".to_owned(),
        ] {
            let note = Note {
                closed: Some(closed),
                ..Note::default()
            };
            assert_eq!(
                noted(&stamp(1), &note, b"{}")
                    .map_err(|error| error.kind())
                    .err(),
                Some(io::ErrorKind::InvalidInput),
                "{note:?} makes no frame"
            );
            assert_eq!(
                keep_noted(
                    home.folder(),
                    "claude-code",
                    &stamp(1),
                    &note,
                    b"{}",
                    &BOUND
                )
                .map_err(|error| error.kind())
                .err(),
                Some(io::ErrorKind::InvalidInput),
                "{note:?} is not kept"
            );
            let mut rest = vec![
                u8::try_from(note.closed.as_ref().map_or(0, String::len))
                    .expect("a field's length"),
            ];
            rest.extend_from_slice(note.closed.as_deref().unwrap_or_default().as_bytes());
            rest.extend_from_slice(b"{}");
            assert_eq!(Note::read(CLOSED, &rest), None, "{note:?} does not read");
        }
        assert!(
            waiting(home.folder()).expect("the spool reads").is_empty(),
            "the spool holds nothing"
        );

        let mut rest = vec![MARK[0]];
        rest.extend_from_slice(&hiding);
        assert_eq!(
            &rest[..MARK.len()],
            &MARK[..],
            "the field begins with a whole mark"
        );
        rest.extend_from_slice(b"{}");
        kept(home.folder(), "claude-code", &stamp(1), &even(1));
        let folder = home.folder().join(SPOOL).join("claude-code");
        OpenOptions::new()
            .append(true)
            .open(folder.join(OPEN))
            .expect("open.log opens to append")
            .write_all(&framed(&stamp(2), CLOSED, &rest).expect("a frame"))
            .expect("a frame made by hand");
        kept(home.folder(), "claude-code", &stamp(3), &even(3));
        let mut handed = Vec::new();
        let drained = drain(home.folder(), |hook, body| {
            handed.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the pass drains");
        assert_eq!(
            handed,
            [(stamp(1), even(1)), (stamp(3), even(3))],
            "the frame whose field holds a mark is set aside, and neither it nor the frame hidden in it is handed"
        );
        assert_eq!((drained.taken, drained.unread), (2, 1));
    }

    /// The reading of a note refuses a bit that this build does not know by itself, and not only
    /// through the reading of the frame around it (the review of #583, low 3).
    #[test]
    fn a_note_of_a_bit_that_this_build_does_not_know_does_not_read() {
        for bit in (0..8)
            .map(|at| 1_u8 << at)
            .filter(|bit| KNOWN_FLAGS & bit == 0)
        {
            assert_eq!(Note::read(bit, b"{}"), None, "the bit {bit:#04x}");
            assert_eq!(
                Note::read(CLOSED | bit, b"\x01r{}"),
                None,
                "the bit {bit:#04x} beside a field that reads"
            );
        }
        assert_eq!(
            Note::read(CLOSED, b"\x01r{}"),
            Some((
                Note {
                    closed: Some("r".to_owned()),
                    ..Note::default()
                },
                &b"{}"[..]
            ))
        );
    }

    /// A note goes with its hook through a handing before a hook that ends a turn, and through the
    /// settling that writes a hook that it left into a new segment (the review of #583, low 4).
    #[test]
    fn a_note_goes_with_its_hook_through_a_handing_and_its_settling() {
        let home = Home::new("spool-note-until").expect("a home of the test");
        let note = |n: u8| Note {
            closed: Some(format!("rule-{n}")),
            stated: Some(format!("2.1.{n}")),
            waited: hive_core::time::Duration::from_millis(u64::from(n)).ok(),
            let_go: None,
            process: Some(Named::One(
                Process {
                    id: n.into(),
                    made: 7,
                },
                None,
            )),
        };
        for n in 1..=3 {
            keep_noted(
                home.folder(),
                "claude-code",
                &stamp(n),
                &note(n),
                &even(n),
                &BOUND,
            )
            .expect("a hook is kept");
        }
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(2),
            &mut Every(|hook: &Spooled, body: &[u8]| {
                Ok(Some((hook.stamp, hook.note.clone(), body.to_vec())))
            }),
        )
        .expect("the spool hands");
        assert_eq!(
            given,
            [(stamp(1), note(1), even(1)), (stamp(2), note(2), even(2))],
            "each hook up to the stamp is handed with its note"
        );
        handed
            .settle(
                [Ok(()), Err(io::Error::other("the hub answered 503"))],
                &Asides::UNSEARCHED,
            )
            .expect_err("a take that failed is said");
        let mut left = Vec::new();
        drain(home.folder(), |hook, body| {
            left.push((hook.stamp, hook.note.clone(), body.to_vec()));
            Ok(())
        })
        .expect("the pass drains");
        assert_eq!(
            left,
            [(stamp(2), note(2), even(2)), (stamp(3), note(3), even(3))],
            "the hook that the settling left, written again, and the one after it keep their notes"
        );
    }

    /// What a pass sets aside never takes the place of what was set aside before (the review of
    /// #463, F4): a hook refused for what it holds lies aside under the name of its hook, and a
    /// second of that name and a file of the form of earlier builds of that name, each under a name of
    /// its own.
    #[test]
    fn nothing_set_aside_takes_the_place_of_what_was_set_aside_before() {
        let home = Home::new("spool-aside").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let unread = folder.join(UNREAD);
        let refusing = |_: &Spooled, _: &[u8]| -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "it does not read",
            ))
        };
        let body = |n: u8| format!(r#"{{"kept":{n}}}"#).into_bytes();
        // One hook kept twice, as a shim that kept it once and its daemon once, refused each time.
        for n in 1..=2 {
            kept(home.folder(), "claude-code", &stamp(1), &body(n));
            let drained = drain(home.folder(), refusing).expect("the pass drains");
            assert_eq!((drained.taken, drained.unread), (0, 1));
        }
        let named = format!("{}.{ENDING}", stamp(1).text());
        write_own(&folder.join(&named), &body(3)).expect("a file of the earlier form");
        assert_eq!(
            drain(home.folder(), refusing)
                .expect("the pass drains")
                .unread,
            1
        );
        let stem = stamp(1).text();
        let frame = |n: u8| framed(&stamp(1), NO_FLAGS, &body(n)).expect("a frame");
        let mut expected = vec![
            (format!("masked-{named}"), frame(1)),
            (format!("masked-{stem}-1.{ENDING}"), frame(2)),
            (format!("masked-{stem}-2.{ENDING}"), body(3)),
        ];
        expected.sort();
        let aside: Vec<(String, Vec<u8>)> = names(&unread)
            .into_iter()
            .map(|name| {
                let bytes = fs::read(unread.join(&name)).expect("a file set aside");
                (name, bytes)
            })
            .collect();
        assert_eq!(aside, expected, "each lies aside under a name of its own");
    }

    /// The drain reads a segment under its exclusive lock, which refuses the shared lock of a
    /// writer (the review of #463, F5): no writer that opened the file before its rename writes
    /// into it while it is read. The seam after the lock asks for the shared lock as a writer
    /// does, without waiting.
    #[test]
    fn the_drain_reads_a_segment_under_its_exclusive_lock_which_refuses_a_writer() {
        let home = Home::new("spool-exclusive").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let asked = Rc::new(RefCell::new(Vec::new()));
        testing::on_segment_locked(Some(Box::new({
            let asked = Rc::clone(&asked);
            move |segment: &Path| {
                let writer = Handle::new(
                    OpenOptions::new()
                        .read(true)
                        .append(true)
                        .open(segment)
                        .expect("a writer opens the segment"),
                );
                asked
                    .borrow_mut()
                    .push(locked(&writer, Lock::Shared, false).map_err(|why| why.to_string()));
            }
        })));
        let drained = drain(home.folder(), |_, _| Ok(()));
        testing::on_segment_locked(None);
        assert_eq!(drained.map(|drained| drained.taken).ok(), Some(1));
        assert_eq!(
            *asked.borrow(),
            [Ok(false)],
            "the shared lock of a writer is refused while the drain reads the segment"
        );
    }

    /// A handing of a test that goes on to `segments` segments, and then ends as a budget that ran
    /// out, and ends at a segment whose lock writers hold; it hands every hook that it reads.
    struct Budget {
        /// The segments that it goes on to.
        segments: usize,
        /// Each time that it was asked to go on, whether writers held the segment.
        asked: Vec<bool>,
    }

    impl Handing<Stamp> for Budget {
        fn look(&mut self, _: &Spooled, _: Option<&io::Error>) -> io::Result<bool> {
            Ok(true)
        }

        fn segment(&mut self, _: &Path, held: Held) -> io::Result<bool> {
            self.asked.push(held != Held::Not);
            if held != Held::Not || self.asked.len() > self.segments {
                return Err(io::Error::other("the budget ran out"));
            }
            Ok(true)
        }

        fn hand(&mut self, hook: &Spooled, _: &[u8]) -> io::Result<Option<Stamp>> {
            Ok(Some(hook.stamp))
        }
    }

    /// The handing ahead of an end goes on to a segment only where it is told to (the review of
    /// #463, L2 and L3): one whose budget ran out before a segment neither locks nor reads it, and
    /// one whose lock writers hold past its budget ends there. Either way it hands no hook, so that
    /// the end waits behind them, and every hook stays for a pass.
    #[test]
    fn a_handing_ends_at_a_segment_past_its_budget_and_every_hook_waits_for_a_pass() {
        let home = Home::new("spool-budget").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        for n in 1..=2 {
            kept(home.folder(), "claude-code", &stamp(n), b"{}");
            assert_eq!(sealed(&folder), None);
        }
        let locks = Rc::new(Cell::new(0));
        testing::on_segment_locked(Some(Box::new({
            let locks = Rc::clone(&locks);
            move |_: &Path| locks.set(locks.get() + 1)
        })));
        let mut budget = Budget {
            segments: 1,
            asked: Vec::new(),
        };
        let (handed, given) =
            hand_until(home.folder(), &stamp(9), &mut budget).expect("the spool hands");
        testing::on_segment_locked(None);
        assert!(
            handed.cut() && given.is_empty(),
            "the handing ends before it hands a hook: {given:?}"
        );
        assert_eq!(
            (locks.get(), budget.asked),
            (1, vec![false, false]),
            "the segment after the budget is neither locked nor read"
        );
        assert!(
            handed
                .settle(Vec::new(), &Asides::UNSEARCHED)
                .is_err_and(|error| error.to_string() == "the budget ran out")
        );
        kept(home.folder(), "claude-code", &stamp(3), b"{}");
        let open = folder.join(OPEN);
        let writer = opened_to_append(&open).expect("a writer opens the file");
        assert!(locked(&writer, Lock::Shared, true).expect("the writer locks"));
        let mut budget = Budget {
            segments: 9,
            asked: Vec::new(),
        };
        let (handed, given) =
            hand_until(home.folder(), &stamp(9), &mut budget).expect("the spool hands");
        assert!(
            handed.cut() && given.is_empty(),
            "the handing ends at the segment that the writer holds: {given:?}"
        );
        assert_eq!(
            budget.asked.last(),
            Some(&true),
            "the handing is told that writers hold the segment"
        );
        drop(writer);
        assert_eq!(
            held(home.folder()),
            [stamp(1), stamp(2), stamp(3)],
            "every hook waits for a pass"
        );
    }

    /// A pass removes the count that earlier builds kept beside the folder of a harness once the
    /// folder holds no file of their form (the review of #463, L4), and not while it does.
    #[test]
    fn a_pass_removes_the_count_of_earlier_builds_once_their_files_are_drained() {
        let home = Home::new("spool-count").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        make_own_folder(home.folder()).expect("the home");
        make_own_folder(&home.folder().join(SPOOL)).expect("the spool");
        make_own_folder(&folder).expect("the folder of the harness");
        let count = home
            .folder()
            .join(SPOOL)
            .join(format!("claude-code.{COUNT}"));
        write_own(&count, b"1 2").expect("the count of an earlier build");
        write_own(&folder.join(format!("{}.{ENDING}", stamp(1).text())), b"{}")
            .expect("a file of the earlier form");
        let busy = drain(home.folder(), |_, _| {
            Err(io::Error::other("the hub answered 503"))
        });
        assert!(busy.is_err(), "the keeper is busy");
        assert!(
            count.exists(),
            "the count stays while a file of the earlier form is there"
        );
        drain(home.folder(), |_, _| Ok(())).expect("the pass takes the file");
        assert!(
            count.exists(),
            "the pass that found the file leaves the count to the next"
        );
        drain(home.folder(), |_, _| Ok(())).expect("the next pass drains");
        assert!(
            !count.exists(),
            "a pass that finds no file of the earlier form removes the count"
        );
    }

    /// A hook that a handing put in flight, and whose take is then not kept, stays in the spool
    /// whichever of the handing and a pass settles its segment first: the pass that finds it in
    /// flight leaves it to the handing ([`flying`]) and writes it again with the hooks that it
    /// did not take, and so does the handing.
    #[test]
    fn a_hook_in_flight_by_a_handing_whose_take_is_not_kept_stays_whichever_settles_first() {
        let busy = || Err(io::Error::other("the keeper was busy"));
        // The pass settles first: it took the second hook, and the first was in flight.
        let home = Home::new("spool-flight-pass").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        kept(home.folder(), "claude-code", &stamp(2), b"{}");
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(2),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok((hook.stamp == stamp(1)).then_some(()))),
        )
        .expect("the spool hands");
        assert_eq!(given.len(), 1);
        let drained = drain(home.folder(), |hook, _| {
            if hook.stamp == stamp(1) {
                return Err(flying());
            }
            Ok(())
        })
        .expect("the pass drains");
        assert_eq!(drained.taken, 1);
        assert!(handed.settle([busy()], &Asides::UNSEARCHED).is_err());
        assert_eq!(
            held(home.folder()),
            [stamp(1)],
            "the pass wrote the hook in flight again, and the handing did not take it"
        );
        // The handing settles first, inside the takes of the pass, which found both in flight.
        let home = Home::new("spool-flight-hand").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        kept(home.folder(), "claude-code", &stamp(2), b"{}");
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(2),
            &mut Every(|_: &Spooled, _: &[u8]| Ok(Some(()))),
        )
        .expect("the spool hands");
        assert_eq!(given.len(), 2);
        let mut handed = Some(handed);
        drain(home.folder(), |_, _| {
            if let Some(handed) = handed.take() {
                assert!(
                    handed
                        .settle([busy(), Ok(())], &Asides::UNSEARCHED)
                        .is_err()
                );
            }
            Err(flying())
        })
        .expect("the pass drains");
        assert_eq!(
            held(home.folder()),
            [stamp(1)],
            "the handing wrote the hook that it did not take again, and the pass removed nothing"
        );
    }

    /// A writer writes nothing into an `open.log` that others may change, and the shim counts the
    /// hook as not kept (the review of #463, F3; the module doc of `home.rs`, The appended file).
    #[test]
    fn a_writer_writes_nothing_into_an_open_log_that_others_may_change() {
        let home = Home::new("spool-foreign").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let open = home.folder().join(SPOOL).join("claude-code").join(OPEN);
        let before = fs::read(&open).expect("the file reads");
        crate::daemon::home::testing::let_others_write(&open);
        let refused = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| crate::daemon::home::NotOwn::of(error).is_some()),
            "{refused:?}"
        );
        assert_eq!(fs::read(&open).expect("the file reads"), before);
    }

    /// A writer that finds `open.log` held by another program keeps its frame in a segment of its
    /// own (the module doc, The appended file), which no pass sees before its frame is whole: a
    /// pass between the writer's create of the file and its write takes the hooks of `open.log`
    /// alone, and neither takes, nor removes, nor leaves the file being written; the next pass
    /// takes the hook.
    #[test]
    fn a_writer_that_finds_open_log_held_keeps_its_frame_apart_and_no_pass_sees_it_half_written() {
        let home = Home::new("spool-apart").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let inner = Rc::new(RefCell::new(None));
        testing::on_apart(Some(Box::new({
            let (home, inner) = (home.folder().to_owned(), Rc::clone(&inner));
            move |_: &Path| {
                let mut taken = Vec::new();
                let drained = drain(&home, |hook, _| {
                    taken.push(hook.stamp);
                    Ok(())
                })
                .map_err(|cut| cut.error.to_string());
                *inner.borrow_mut() = Some((drained, taken));
            }
        })));
        testing::hold_opens(1);
        let apart = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        testing::on_apart(None);
        testing::hold_opens(0);
        assert!(matches!(apart, Ok(Kept::File(_))), "{apart:?}");
        assert_eq!(
            *inner.borrow(),
            Some((
                Ok(Drained {
                    taken: 1,
                    unread: 0,
                    left: Vec::new(),
                    ..Drained::default()
                }),
                vec![stamp(1)]
            )),
            "the pass inside the write takes the hook of open.log alone, and sees nothing of the file being written"
        );
        assert_eq!(
            names(&folder),
            [format!("{}.{SEGMENT}", stamp(2).text())],
            "the segment of the writer takes its name once its frame is whole"
        );
        let mut taken = Vec::new();
        drain(home.folder(), |hook, body| {
            taken.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the next pass drains");
        assert_eq!(
            taken,
            [(stamp(2), b"{}".to_vec())],
            "the next pass takes the hook"
        );
    }

    /// A writer that keeps its frame apart passes over the name of a segment under whose name of
    /// writing a file is there, as one that a writer stopped inside its write left: it keeps the
    /// hook under the next name, and neither removes nor changes the file that it did not create,
    /// which the next pass takes and counts as torn.
    #[test]
    fn a_writer_that_keeps_apart_passes_over_a_file_that_a_stopped_writer_left_for_the_pass() {
        let home = Home::new("spool-apart-left").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        let left = folder.join(format!("{}.{SEGMENT}.new", stamp(2).text()));
        fs::write(&left, b"half").expect("a file that a stopped writer left");
        testing::hold_opens(1);
        let apart = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        testing::hold_opens(0);
        assert!(matches!(apart, Ok(Kept::File(_))), "{apart:?}");
        assert_eq!(
            fs::read(&left).expect("the file left is there"),
            b"half",
            "the file that the writer did not create stays as it was"
        );
        let mut taken = Vec::new();
        drain(home.folder(), |hook, body| {
            taken.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the spool drains");
        assert_eq!(
            taken,
            [(stamp(1), b"{}".to_vec()), (stamp(2), b"{}".to_vec())],
            "a pass takes the hook kept apart under the next name"
        );
        assert!(
            names(&folder).is_empty(),
            "the pass takes the file under its name of writing"
        );
        assert_eq!(
            aside::Gone::read(&folder).torn,
            1,
            "and counts its bytes as torn"
        );
    }

    /// A writer that keeps its frame apart renames its file to its segment before it closes it,
    /// and holds its shared lock to the close (the module doc, The appended file): a pass between
    /// the rename and the close finds the segment under its name and leaves it to the next pass,
    /// which takes the hook.
    #[test]
    fn a_pass_leaves_a_segment_kept_apart_to_the_next_pass_until_its_writer_closes_it() {
        let home = Home::new("spool-apart-close").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let segment = home
            .folder()
            .join(SPOOL)
            .join("claude-code")
            .join(format!("{}.{SEGMENT}", stamp(2).text()));
        let inner = Rc::new(RefCell::new(None));
        testing::on_renamed(Some(Box::new({
            let (home, inner) = (home.folder().to_owned(), Rc::clone(&inner));
            move |renamed: &Path| {
                let mut taken = Vec::new();
                let drained = drain(&home, |hook, _| {
                    taken.push(hook.stamp);
                    Ok(())
                })
                .map_err(|cut| cut.error.to_string());
                *inner.borrow_mut() = Some((renamed.to_owned(), drained, taken));
            }
        })));
        testing::hold_opens(1);
        let apart = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        testing::hold_opens(0);
        testing::on_renamed(None);
        assert!(matches!(apart, Ok(Kept::File(_))), "{apart:?}");
        assert_eq!(
            *inner.borrow(),
            Some((
                segment.clone(),
                Ok(Drained {
                    taken: 1,
                    unread: 0,
                    left: vec![(segment.clone(), io::ErrorKind::WouldBlock)],
                    ..Drained::default()
                }),
                vec![stamp(1)]
            )),
            "the pass before the close takes the hook of open.log alone, and leaves the segment"
        );
        let mut taken = Vec::new();
        drain(home.folder(), |hook, body| {
            taken.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the next pass drains");
        assert_eq!(
            taken,
            [(stamp(2), b"{}".to_vec())],
            "the next pass takes the hook"
        );
        assert!(!segment.exists(), "the segment goes once its hook is taken");
    }

    /// A rename of a segment kept apart that the system refuses is tried again, a thousand times
    /// in all with a yield between (the module doc, The appended file): a rename that holds at
    /// the last try keeps the hook, and one that never holds removes the file, its error says so,
    /// and the hook is not kept.
    #[test]
    fn a_refused_rename_of_a_segment_kept_apart_is_tried_again_and_said_where_it_never_holds() {
        let home = Home::new("spool-apart-rename").expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        testing::hold_opens(1);
        testing::refuse_renames(LOCK_TRIES - 1);
        let late = keep(home.folder(), "claude-code", &stamp(1), b"{}", &BOUND);
        let asked_late = testing::renames_asked();
        testing::hold_opens(1);
        testing::refuse_renames(LOCK_TRIES);
        let never = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        let asked_never = testing::renames_asked();
        testing::hold_opens(0);
        testing::refuse_renames(0);
        assert!(matches!(late, Ok(Kept::File(_))), "{late:?}");
        assert_eq!(
            (asked_late, asked_never),
            (LOCK_TRIES, LOCK_TRIES),
            "the rename is asked until it holds, and no more than a thousand times"
        );
        let error = never.expect_err("a segment that never takes its name keeps no hook");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
        assert!(
            error
                .to_string()
                .contains(&format!("in {LOCK_TRIES} tries, so its hook is not kept")),
            "{error}"
        );
        assert_eq!(
            names(&folder),
            [format!("{}.{SEGMENT}", stamp(1).text())],
            "the file that did not take its name is removed"
        );
        let mut taken = Vec::new();
        drain(home.folder(), |hook, _| {
            taken.push(hook.stamp);
            Ok(())
        })
        .expect("the spool drains");
        assert_eq!(taken, [stamp(1)]);
    }

    /// On Windows the handle of a writer that keeps its frame apart holds the right of deletion
    /// from the create on (the module doc, The appended file): another program that opens the
    /// file meanwhile without the share of deletion is refused, and one that opens it with that
    /// share and holds it open does not refuse the rename, which holds at its first try.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_program_that_opens_a_segment_kept_apart_cannot_refuse_its_rename() {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let home = Home::new("spool-apart-share").expect("a home of the test");
        let unshared = Rc::new(RefCell::new(None));
        let shared = Rc::new(RefCell::new(None));
        testing::on_apart(Some(Box::new({
            let (unshared, shared) = (Rc::clone(&unshared), Rc::clone(&shared));
            move |writing: &Path| {
                *unshared.borrow_mut() = Some(
                    OpenOptions::new()
                        .read(true)
                        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                        .open(writing)
                        .map(drop)
                        .map_err(|error| error.raw_os_error()),
                );
                *shared.borrow_mut() = OpenOptions::new()
                    .read(true)
                    .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
                    .open(writing)
                    .ok();
            }
        })));
        testing::hold_opens(1);
        testing::refuse_renames(0);
        let apart = keep(home.folder(), "claude-code", &stamp(1), b"{}", &BOUND);
        let asked = testing::renames_asked();
        testing::hold_opens(0);
        testing::on_apart(None);
        assert!(matches!(apart, Ok(Kept::File(_))), "{apart:?}");
        assert_eq!(
            *unshared.borrow(),
            Some(Err(Some(ERROR_SHARING_VIOLATION.cast_signed()))),
            "an open without the share of deletion is refused"
        );
        assert!(
            shared.borrow_mut().take().is_some(),
            "an open with the share of deletion holds through the rename"
        );
        assert_eq!(asked, 1, "the rename holds at its first try");
        let mut taken = Vec::new();
        drain(home.folder(), |hook, _| {
            taken.push(hook.stamp);
            Ok(())
        })
        .expect("the spool drains");
        assert_eq!(taken, [stamp(1)]);
    }

    /// The stamp of the n-th of many hooks of a test.
    fn stamp_of_many(n: u32) -> Stamp {
        let mut seed = [0_u8; SEED_BYTES];
        seed[..4].copy_from_slice(&n.to_be_bytes());
        Stamp {
            at: Timestamp::from_unix_millis(1_893_484_800_000 + i64::from(n)).expect("a time"),
            seed,
        }
    }

    /// A pass hands the hooks that it reads in batches of the most that it is given, in the order
    /// of their stamps, and waits for their outcomes once a batch is handed, in the same order
    /// (the module doc, The drain): a spool of some thousands of hooks drains in one pass, with a
    /// wait for each batch and not for each hook.
    #[test]
    fn a_pass_hands_some_thousands_of_hooks_in_batches_and_drains_them_in_one_pass() {
        const HOOKS: u32 = 3000;
        const MOST: usize = 256;
        let home = Home::new("spool-batches").expect("a home of the test");
        for n in 1..=HOOKS {
            kept(home.folder(), "claude-code", &stamp_of_many(n), b"{}");
        }
        let steps = RefCell::new(Vec::new());
        let drained = drain_batched(
            home.folder(),
            MOST,
            &Asides::UNSEARCHED,
            |hook, _| {
                steps.borrow_mut().push(None);
                (Taking::Later(hook.stamp), ())
            },
            |stamp, ()| {
                steps.borrow_mut().push(Some(stamp));
                Ok(())
            },
            |_, _| {},
        )
        .expect("the pass drains");
        assert_eq!(
            drained,
            Drained {
                taken: u64::from(HOOKS),
                unread: 0,
                left: Vec::new(),
                ..Drained::default()
            }
        );
        assert!(
            waiting(home.folder()).expect("the spool reads").is_empty(),
            "one pass drains the spool"
        );
        let steps = steps.into_inner();
        let runs: Vec<usize> = steps
            .split(Option::is_some)
            .map(<[_]>::len)
            .filter(|&run| run > 0)
            .collect();
        let whole = usize::try_from(HOOKS).expect("a count") / MOST;
        let rest = usize::try_from(HOOKS).expect("a count") % MOST;
        let mut batches = vec![MOST; whole];
        batches.push(rest);
        assert_eq!(runs, batches, "the hooks are handed in batches of the most");
        let waited: Vec<Stamp> = steps.into_iter().flatten().collect();
        let stamps: Vec<Stamp> = (1..=HOOKS).map(stamp_of_many).collect();
        assert_eq!(
            waited, stamps,
            "the outcomes are waited for in the order of the stamps"
        );
    }

    /// A hook of a batch whose outcome is an error stays, or is set aside, as it would alone, and
    /// the hooks beside it count as what became of each (the module doc, The drain): an error that
    /// ends the pass leaves its hook for the next pass, a hook refused for what it holds is set
    /// aside, and the others of the batch, after them as well, are taken.
    #[test]
    fn one_hook_of_a_batch_that_fails_stays_while_the_hooks_beside_it_are_taken() {
        let home = Home::new("spool-batch-fails").expect("a home of the test");
        for n in 1..=10 {
            kept(home.folder(), "claude-code", &stamp(n), b"{}");
        }
        let cut = drain_batched(
            home.folder(),
            16,
            &Asides::UNSEARCHED,
            |hook, _| (Taking::Later(hook.stamp), ()),
            |at, ()| {
                if at == stamp(4) {
                    Err(io::Error::other("the keeper failed the hook"))
                } else if at == stamp(7) {
                    Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the hook is refused",
                    ))
                } else {
                    Ok(())
                }
            },
            |_, _| {},
        )
        .expect_err("the failed hook ends the pass");
        assert_eq!(cut.error.to_string(), "the keeper failed the hook");
        assert_eq!(
            cut.drained,
            Drained {
                taken: 8,
                unread: 1,
                left: Vec::new(),
                ..Drained::default()
            },
            "the hooks beside the failed one are taken, and the refused one is set aside"
        );
        let stamps: Vec<Stamp> = waiting(home.folder())
            .expect("the spool reads")
            .into_iter()
            .map(|hook| hook.stamp)
            .collect();
        assert_eq!(
            stamps,
            [stamp(4)],
            "the failed hook stays for the next pass"
        );
        let mut taken = Vec::new();
        drain(home.folder(), |hook, _| {
            taken.push(hook.stamp);
            Ok(())
        })
        .expect("the next pass drains");
        assert_eq!(taken, [stamp(4)], "the next pass takes it");
    }

    /// The outcomes of a batch, and that of a hook whose outcome comes at once, are handed to
    /// `synced` once they all came and before any counts (the module doc, The drain): a take that
    /// it turns into an error leaves its hook in the spool for a later pass, as the daemon does
    /// where the store was not synced through the take, and nothing of the pass is settled before.
    #[test]
    fn a_take_that_the_sync_turns_into_an_error_leaves_its_hook_for_a_later_pass() {
        let home = Home::new("spool-batch-synced").expect("a home of the test");
        for n in 1..=5 {
            kept(home.folder(), "claude-code", &stamp(n), b"{}");
        }
        let spooled = |home: &Home| waiting(home.folder()).expect("the spool reads").len();
        let handed = RefCell::new(Vec::new());
        let cut = drain_batched(
            home.folder(),
            4,
            &Asides::UNSEARCHED,
            |hook, _| {
                if hook.stamp == stamp(5) {
                    (Taking::Now(Ok(())), ())
                } else {
                    (Taking::Later(()), ())
                }
            },
            |(), ()| Ok(()),
            |stamps, taken| {
                assert_eq!(stamps, [1, 2, 3, 4].map(stamp), "in their order");
                handed.borrow_mut().push(taken.len());
                assert_eq!(spooled(&home), 5, "nothing is settled before the sync");
                for taken in taken.iter_mut() {
                    *taken = Err(io::Error::other("the store was not synced"));
                }
            },
        )
        .expect_err("a take that the sync failed ends the pass");
        assert_eq!(cut.drained.taken, 0, "{cut:?}");
        assert_eq!(
            handed.into_inner(),
            [4],
            "the outcomes of the batch are handed together"
        );
        assert_eq!(spooled(&home), 5, "every hook stays for a later pass");
        let handed = RefCell::new(Vec::new());
        let drained = drain_batched(
            home.folder(),
            4,
            &Asides::UNSEARCHED,
            |hook, _| {
                if hook.stamp == stamp(5) {
                    (Taking::Now(Ok(())), ())
                } else {
                    (Taking::Later(()), ())
                }
            },
            |(), ()| Ok(()),
            |stamps, taken| {
                assert_eq!(stamps.len(), taken.len());
                handed.borrow_mut().push(taken.len());
            },
        )
        .expect("the later pass drains");
        assert_eq!(drained.taken, 5, "{drained:?}");
        assert_eq!(
            handed.into_inner(),
            [4, 1],
            "the batch, then the hook whose outcome came at once"
        );
        assert_eq!(spooled(&home), 0, "the later pass takes every hook");
    }

    /// On Windows a writer keeps its hook apart while another program holds `open.log` under an
    /// oplock, or without the share of writing (the module doc, The appended file): it waits for
    /// neither, writes nothing into the file held, and a pass takes every hook.
    #[cfg(windows)]
    #[test]
    fn on_windows_a_writer_keeps_its_hook_apart_while_another_program_holds_open_log() {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let home = Home::new("spool-held-win").expect("a home of the test");
        kept(home.folder(), "claude-code", &stamp(1), b"{}");
        let open = home.folder().join(SPOOL).join("claude-code").join(OPEN);
        let before = fs::read(&open).expect("the file reads");
        let oplock = crate::daemon::home::testing::oplock::hold(&open);
        let under_oplock = keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND);
        drop(oplock);
        assert!(
            matches!(under_oplock, Ok(Kept::File(_))),
            "under an oplock: {under_oplock:?}"
        );
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&open)
            .expect("another program opens the file without the share of writing");
        let unshared = keep(home.folder(), "claude-code", &stamp(3), b"{}", &BOUND);
        drop(holder);
        assert!(
            matches!(unshared, Ok(Kept::File(_))),
            "without the share of writing: {unshared:?}"
        );
        assert_eq!(
            fs::read(&open).expect("the file reads"),
            before,
            "nothing is written into the file held"
        );
        let mut taken = Vec::new();
        drain(home.folder(), |hook, _| {
            taken.push(hook.stamp);
            Ok(())
        })
        .expect("the spool drains");
        assert_eq!(taken, [stamp(1), stamp(2), stamp(3)]);
    }

    /// A handing that stops once, at the look of a hook or at the lock of its first segment, until
    /// the pass beside it says go.
    struct Stopping {
        at: mpsc::Sender<()>,
        go: mpsc::Receiver<()>,
        look_at: Option<Stamp>,
        at_segment: bool,
    }

    impl Stopping {
        fn stop(&mut self) {
            self.at.send(()).expect("the pass hears");
            self.go.recv().expect("the pass says go");
        }
    }

    impl Handing<u8> for Stopping {
        fn look(&mut self, hook: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
            if refused.is_none() && self.look_at == Some(hook.stamp) {
                self.look_at = None;
                self.stop();
            }
            Ok(refused.is_none())
        }

        fn segment(&mut self, _: &Path, held: Held) -> io::Result<bool> {
            if held == Held::Not && self.at_segment {
                self.at_segment = false;
                self.stop();
            }
            Ok(true)
        }

        fn hand(&mut self, hook: &Spooled, _: &[u8]) -> io::Result<Option<u8>> {
            Ok(Some(hook.stamp.seed[0]))
        }
    }

    /// Hooks 1 to 3 in one segment, a handing until a later stamp that stops at the look of
    /// `look_at` or at the lock of its segment, and beside it a pass that takes hook 1 while the
    /// handing stops and ends at hook 2 on a keeper that is busy, so that it writes 2 and 3 again
    /// under a new name: whether the handing ended, what it gave, and what the spool holds then.
    fn a_handing_beside_a_pass_that_writes_a_segment_again(
        look_at: Option<Stamp>,
        at_segment: bool,
    ) -> (bool, Vec<u8>, Vec<u8>) {
        let home = Home::new("spool-moved").expect("a home of the test");
        let root = home.folder().to_path_buf();
        for n in 1..=3 {
            kept(&root, "claude-code", &stamp(n), &even(n));
        }
        let (at_tx, at_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel();
        let (start_tx, start_rx) = mpsc::channel::<()>();
        let handing = {
            let root = root.clone();
            thread::spawn(move || {
                start_rx.recv().expect("the handing starts");
                let mut stopping = Stopping {
                    at: at_tx,
                    go: go_rx,
                    look_at,
                    at_segment,
                };
                hand_until(&root, &stamp(9), &mut stopping)
                    .map(|(handed, given)| (handed.cut(), given))
                    .expect("the spool hands")
            })
        };
        let pass = drain(&root, |hook, _| {
            if hook.stamp == stamp(1) {
                start_tx.send(()).expect("the handing starts");
                at_rx.recv().expect("the handing stops");
                Ok(())
            } else {
                Err(io::Error::other("the keeper is busy"))
            }
        });
        assert_eq!(
            pass.map_err(|cut| cut.drained.taken).err(),
            Some(1),
            "the pass takes hook 1 and ends at hook 2"
        );
        go_tx.send(()).expect("the handing goes on");
        let (cut, given) = handing.join().expect("the handing");
        let spool = held(&root).iter().map(|stamp| stamp.seed[0]).collect();
        (cut, given, spool)
    }

    /// A hook whose segment a pass wrote again under a new name while the handing read the hooks
    /// before it is gone from its place and still in the spool: the handing ends, so that the hook
    /// that ends waits behind it, and never passes over it as taken (the re-check of #463, D1).
    #[test]
    fn a_handing_that_finds_a_hook_moved_from_its_place_ends_and_passes_over_none() {
        let (cut, given, spool) =
            a_handing_beside_a_pass_that_writes_a_segment_again(Some(stamp(3)), false);
        assert!(
            cut,
            "the handing ends at hook 3, which the spool still holds"
        );
        assert_eq!(given, [1, 2]);
        assert_eq!(spool, [2, 3]);
    }

    /// A segment that a pass wrote again under a new name between the listing of the handing and
    /// its lock is gone at the lock: the handing lists the folder again and hands the hooks from
    /// their new place (the re-check of #463, D1).
    #[test]
    fn a_handing_whose_segment_moves_before_its_lock_lists_the_folder_again_and_hands_its_hooks() {
        let (cut, given, spool) = a_handing_beside_a_pass_that_writes_a_segment_again(None, true);
        assert!(!cut, "the handing hands every hook ahead of the end");
        assert_eq!(given, [2, 3]);
        assert_eq!(spool, [2, 3], "the handing settles nothing here");
    }

    /// A handing that asks again where the writers or the system held a segment or `open.log`,
    /// `held` times at most, and ends then, as a budget does.
    struct Asking {
        held: u32,
        asked: u32,
    }

    impl Handing<u8> for Asking {
        fn look(&mut self, _: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
            Ok(refused.is_none())
        }

        fn segment(&mut self, _: &Path, held: Held) -> io::Result<bool> {
            if held == Held::Not {
                return Ok(true);
            }
            self.asked += 1;
            if self.asked > self.held {
                return Err(io::Error::other("the budget of the test ran out"));
            }
            Ok(true)
        }

        fn hand(&mut self, hook: &Spooled, _: &[u8]) -> io::Result<Option<u8>> {
            Ok(Some(hook.stamp.seed[0]))
        }
    }

    /// A rename of `open.log` that the system refuses now is asked for again within the budget of
    /// the handing, which hands the hooks of `open.log` once it holds, and ends at its budget where
    /// it never does, rather than pass over them; a pass leaves the file to the next pass (the
    /// re-check of #463, D1).
    #[test]
    fn a_handing_asks_again_where_the_rename_of_open_log_is_refused_and_ends_at_its_budget() {
        let home = Home::new("spool-seal-refused").expect("a home of the test");
        let root = home.folder();
        for n in 1..=2 {
            kept(root, "claude-code", &stamp(n), &even(n));
        }
        testing::refuse_seals(2);
        let mut asking = Asking { held: 5, asked: 0 };
        let (handed, given) = hand_until(root, &stamp(9), &mut asking).expect("the spool hands");
        assert_eq!(
            testing::seals_asked(),
            3,
            "two refused renames and one that holds"
        );
        assert_eq!((handed.cut(), given), (false, vec![1, 2]));
        handed
            .settle([Ok(()), Ok(())], &Asides::UNSEARCHED)
            .expect("the handing settles");
        for n in 3..=4 {
            kept(root, "claude-code", &stamp(n), &even(n));
        }
        testing::refuse_seals(u32::MAX);
        let mut asking = Asking { held: 5, asked: 0 };
        let (handed, given) = hand_until(root, &stamp(9), &mut asking).expect("the spool hands");
        assert_eq!(
            testing::seals_asked(),
            6,
            "the first ask and five within the budget"
        );
        assert!(handed.cut(), "the handing ends at its budget");
        assert!(given.is_empty(), "and hands no hook: {given:?}");
        let drained = drain(root, |_, _| Ok(())).expect("the pass drains");
        testing::refuse_seals(0);
        assert_eq!(
            drained.left,
            [(
                root.join(SPOOL).join("claude-code").join(OPEN),
                io::ErrorKind::PermissionDenied
            )],
            "a pass leaves open.log to the next pass"
        );
        assert_eq!(held(root), [stamp(3), stamp(4)]);
    }

    /// On Windows a program that holds `open.log` without the share of deletion refuses its rename:
    /// the handing ends at its budget rather than pass over the hooks of `open.log` (the re-check of
    /// #463, D1).
    #[cfg(windows)]
    #[test]
    fn on_windows_a_handing_ends_where_a_program_holds_open_log_without_the_share_of_deletion() {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        let home = Home::new("spool-seal-held").expect("a home of the test");
        let root = home.folder();
        let open = root.join(SPOOL).join("claude-code").join(OPEN);
        kept(root, "claude-code", &stamp(1), &even(1));
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&open)
            .expect("a program holds open.log without the share of deletion");
        kept(root, "claude-code", &stamp(2), &even(2));
        let mut asking = Asking { held: 3, asked: 0 };
        let (handed, given) = hand_until(root, &stamp(9), &mut asking).expect("the spool hands");
        drop(holder);
        assert!(handed.cut(), "the handing ends at its budget");
        assert!(given.is_empty(), "and hands no hook: {given:?}");
        assert_eq!(held(root), [stamp(1), stamp(2)]);
    }

    /// Runs `act` the first time that a scan of this thread lists a folder.
    fn once(act: impl FnOnce(&Path) + 'static) -> testing::Locking {
        let mut act = Some(act);
        Box::new(move |folder: &Path| {
            if let Some(act) = act.take() {
                act(folder);
            }
        })
    }

    /// [`waiting`] finds a hook whose `open.log` a pass renames, and hooks whose segment a pass
    /// writes again, between its listing and its read (the re-check of #463, D2).
    #[test]
    fn waiting_finds_the_hooks_that_a_pass_renames_or_writes_again_while_it_lists() {
        let home = Home::new("spool-waiting-renamed").expect("a home of the test");
        let root = home.folder().to_path_buf();
        kept(&root, "claude-code", &stamp(1), &even(1));
        testing::on_listed(Some(once(|folder| assert_eq!(sealed(folder), None))));
        let seen = waiting(&root).expect("the spool reads");
        testing::on_listed(None);
        assert_eq!(
            seen.iter().map(|hook| hook.stamp).collect::<Vec<_>>(),
            [stamp(1)]
        );
        let home = Home::new("spool-waiting-written-again").expect("a home of the test");
        let root = home.folder().to_path_buf();
        for n in 1..=3 {
            kept(&root, "claude-code", &stamp(n), &even(n));
        }
        assert_eq!(sealed(&root.join(SPOOL).join("claude-code")), None);
        let pass = {
            let root = root.clone();
            once(move |_| {
                let pass = drain(&root, |hook, _| {
                    if hook.stamp == stamp(1) {
                        Ok(())
                    } else {
                        Err(io::Error::other("the keeper is busy"))
                    }
                });
                assert_eq!(pass.map_err(|cut| cut.drained.taken).err(), Some(1));
            })
        };
        testing::on_listed(Some(pass));
        let seen = waiting(&root).expect("the spool reads");
        testing::on_listed(None);
        assert_eq!(
            seen.iter().map(|hook| hook.stamp).collect::<Vec<_>>(),
            [stamp(2), stamp(3)]
        );
        assert_eq!(held(&root), [stamp(2), stamp(3)]);
    }

    /// [`waiting`] reads the hook of `open.log` at whatever moment of its listing a pass renames the
    /// file: on Windows a listing that a rename runs beside may name the file under neither of its
    /// names, and listing again finds no file that no listing named, so a scan lists under the lock
    /// of the renames ([`SEGMENTS`]; the re-check of #463, D2'). Without that lock this read an empty
    /// spool in about half of the rounds on Windows; a read that the system refused is an error,
    /// never an empty spool. The folder holds some hundreds of files that do not read, named
    /// between the name of the segment and `open.log`, so that a listing reads the folder from the
    /// system in several parts and the rename falls inside it more often. The segment takes the
    /// name `open.log` again after each round, under that lock as each rename of this process
    /// does, so that the next round renames it again.
    #[test]
    fn waiting_reads_the_hook_of_open_log_whatever_moment_a_pass_renames_it() {
        const ROUNDS: u32 = 100;
        let home = Home::new("spool-waiting-beside-a-rename").expect("a home of the test");
        let root = home.folder().to_path_buf();
        let folder = root.join(SPOOL).join("claude-code");
        kept(&root, "claude-code", &stamp(1), &even(1));
        for n in 0..400 {
            fs::write(folder.join(format!("filler-{n:03}")), b"")
                .expect("a file that does not read");
        }
        let (mut empty, mut refused, mut kept_back) = (0_u32, Vec::new(), Vec::new());
        for _ in 0..ROUNDS {
            let start = Arc::new(Barrier::new(2));
            let pass = {
                let (start, folder) = (Arc::clone(&start), folder.clone());
                thread::spawn(move || {
                    start.wait();
                    sealed(&folder)
                })
            };
            start.wait();
            match waiting(&root) {
                Ok(hooks) if hooks.is_empty() => empty += 1,
                Ok(_) => {}
                Err(error) => refused.push(error.kind()),
            }
            if let Some((_, kind)) = pass.join().expect("the pass ends") {
                kept_back.push(kind);
                continue;
            }
            let _renames = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
            fs::rename(segment_of_the_drain(&folder), folder.join(OPEN))
                .expect("the segment takes the name of open.log again");
        }
        assert_eq!(
            empty, 0,
            "the spool read as empty in {empty} of {ROUNDS} rounds while it held a hook (refused reads {refused:?}, refused renames {kept_back:?})"
        );
        assert_eq!(
            waiting(&root)
                .expect("the spool reads")
                .iter()
                .map(|hook| hook.stamp)
                .collect::<Vec<_>>(),
            [stamp(1)]
        );
    }

    /// [`waiting`] is an error where the system refuses the read of a file of the spool now, as
    /// while another program holds it without the share of reading on Windows, or while its rights
    /// let no one read it on the other systems, rather than a spool without the hooks of that file;
    /// and it reads them once the file reads (the re-check of #463, D2').
    #[test]
    fn waiting_is_an_error_where_the_read_of_a_file_is_refused() {
        let home = Home::new("spool-waiting-refused").expect("a home of the test");
        let root = home.folder();
        let folder = root.join(SPOOL).join("claude-code");
        for n in 1..=2 {
            kept(root, "claude-code", &stamp(n), &even(n));
        }
        assert_eq!(sealed(&folder), None);
        kept(root, "claude-code", &stamp(3), &even(3));
        let segment = segment_of_the_drain(&folder);
        #[cfg(windows)]
        let holder = {
            use std::os::windows::fs::OpenOptionsExt as _;
            use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_WRITE;
            OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_WRITE)
                .open(&segment)
                .expect("a program holds the segment without the share of reading")
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&segment, fs::Permissions::from_mode(0o000))
                .expect("the rights change");
        }
        let read = waiting(root);
        #[cfg(windows)]
        drop(holder);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&segment, fs::Permissions::from_mode(0o600))
                .expect("the rights change back");
        }
        let name = segment.file_name().expect("a name").to_string_lossy();
        assert!(
            read.as_ref()
                .is_err_and(|error| error.to_string().contains(&*name)),
            "the read of {name} is refused: {read:?}"
        );
        assert_eq!(
            waiting(root)
                .expect("the spool reads")
                .iter()
                .map(|hook| hook.stamp)
                .collect::<Vec<_>>(),
            [stamp(1), stamp(2), stamp(3)]
        );
    }

    /// A folder whose segment moves under each listing ends the handing and is the error of
    /// [`waiting`] at the last listing, rather than read as a spool without the hook.
    #[test]
    fn a_folder_whose_files_move_under_each_listing_ends_the_handing_and_the_reading() {
        let home = Home::new("spool-moving").expect("a home of the test");
        let root = home.folder().to_path_buf();
        let folder = root.join(SPOOL).join("claude-code");
        kept(&root, "claude-code", &stamp(1), &even(1));
        assert_eq!(sealed(&folder), None);
        let listings = Rc::new(Cell::new(0_u32));
        let moving = {
            let listings = Rc::clone(&listings);
            Box::new(move |folder: &Path| {
                listings.set(listings.get() + 1);
                let segment = segment_of_the_drain(folder);
                let to = new_segment(folder).expect("a name of the drain");
                fs::rename(&segment, to).expect("the segment moves");
            })
        };
        testing::on_listed(Some(moving));
        let read = waiting(&root);
        let handed = hand_until(
            &root,
            &stamp(9),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
        );
        testing::on_listed(None);
        assert!(read.is_err(), "{read:?}");
        let (handed, given) = handed.expect("the spool hands");
        assert!(handed.cut(), "the handing ends");
        assert!(given.is_empty(), "{given:?}");
        assert_eq!(listings.get(), 2 * LISTINGS_MOST);
        assert_eq!(held(&root), [stamp(1)]);
    }

    /// A segment whose open or read the system refuses now, as while another program holds it
    /// without the share of reading on Windows, or while its rights let no one read it on the other
    /// systems, is asked for again within the budget of the handing, which ends at it rather than
    /// pass over its hooks, and hands them once it reads; a pass leaves it to the next pass (the
    /// re-check of #463, D1).
    #[test]
    fn a_handing_asks_again_where_the_read_of_a_segment_is_refused_and_ends_at_its_budget() {
        let home = Home::new("spool-read-refused").expect("a home of the test");
        let root = home.folder();
        let folder = root.join(SPOOL).join("claude-code");
        for n in 1..=2 {
            kept(root, "claude-code", &stamp(n), &even(n));
        }
        assert_eq!(sealed(&folder), None);
        let segment = segment_of_the_drain(&folder);
        #[cfg(windows)]
        let holder = {
            use std::os::windows::fs::OpenOptionsExt as _;
            use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_WRITE;
            OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_WRITE)
                .open(&segment)
                .expect("a program holds the segment without the share of reading")
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&segment, fs::Permissions::from_mode(0o000))
                .expect("the rights change");
        }
        let mut asking = Asking { held: 3, asked: 0 };
        let (handed, given) = hand_until(root, &stamp(9), &mut asking).expect("the spool hands");
        assert_eq!(
            asking.asked, 4,
            "three asks within the budget, and the one that ends it"
        );
        assert!(handed.cut(), "the handing ends at its budget");
        assert!(given.is_empty(), "and hands no hook: {given:?}");
        let drained = drain(root, |_, _| Ok(())).expect("the pass drains");
        assert_eq!(drained.taken, 0);
        assert_eq!(
            drained.left.len(),
            1,
            "a pass leaves the segment: {drained:?}"
        );
        #[cfg(windows)]
        drop(holder);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&segment, fs::Permissions::from_mode(0o600))
                .expect("the rights change back");
        }
        let mut asking = Asking { held: 3, asked: 0 };
        let (handed, given) = hand_until(root, &stamp(9), &mut asking).expect("the spool hands");
        assert_eq!((handed.cut(), given), (false, vec![1, 2]));
    }

    /// A folder of the spool that the system does not let the daemon enter is left whole by each pass, which
    /// names it once and takes the hooks of the other folders. A handing asks for it again within its
    /// budget, and ends at it rather than pass over its hooks. They are taken once the folder opens.
    #[test]
    fn a_folder_that_nobody_may_enter_is_left_and_holds_up_no_pass_over_the_others() {
        let home = Home::new("spool-closed").expect("a home of the test");
        let root = home.folder();
        kept(root, "claude-code", &stamp(1), &even(1));
        kept(root, "other-harness", &stamp(2), &even(2));
        let folder = root.join(SPOOL).join("claude-code");
        let closed = testing::closed(&folder);
        for (pass, takes) in [(1, 1), (2, 0)] {
            let drained = drain(root, |_, _| Ok(())).expect("the pass goes to its end");
            assert_eq!(
                (drained.taken, drained.left),
                (
                    takes,
                    vec![(folder.clone(), io::ErrorKind::PermissionDenied)]
                ),
                "pass {pass}"
            );
        }
        assert!(waiting(root).is_err(), "no spool reads as one without it");
        let mut asking = Asking { held: 3, asked: 0 };
        let (handed, given) = hand_until(root, &stamp(9), &mut asking).expect("the spool hands");
        assert_eq!((asking.asked, handed.cut()), (4, true));
        assert!(given.is_empty(), "it hands no hook: {given:?}");
        drop(closed);
        let drained = drain(root, |_, _| Ok(())).expect("the pass drains");
        assert_eq!((drained.taken, drained.left), (1, Vec::new()));
    }

    /// A folder that lets the daemon rename its files and not list them is one that it does not read
    /// either: a pass leaves it whole, and a handing ends at it.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_nobody_may_list_is_left_and_ends_a_handing() {
        let home = Home::new("spool-unlisted").expect("a home of the test");
        let root = home.folder();
        kept(root, "claude-code", &stamp(1), &even(1));
        let folder = root.join(SPOOL).join("claude-code");
        testing::rights(&folder, 0o300);
        let mut asking = Asking { held: 3, asked: 0 };
        let handed = hand_until(root, &stamp(9), &mut asking);
        let drained = drain(root, |_, _| Ok(()));
        testing::rights(&folder, 0o700);
        let (handed, given) = handed.expect("the spool hands");
        assert_eq!((asking.asked, handed.cut(), given), (4, true, Vec::new()));
        let drained = drained.expect("the pass goes to its end");
        assert_eq!(
            (drained.taken, drained.left),
            (0, vec![(folder, io::ErrorKind::PermissionDenied)])
        );
        assert_eq!(held(root), [stamp(1)]);
    }

    /// A folder of the unread that the system does not let the daemon enter holds up no hook: what a pass
    /// would set aside there stays in its place, and the pass names both and goes on.
    #[test]
    fn a_folder_of_the_unread_that_nobody_may_enter_holds_up_no_hook() {
        let home = Home::new("spool-unread-closed").expect("a home of the test");
        let root = home.folder();
        kept(root, "claude-code", &stamp(1), &even(1));
        let folder = root.join(SPOOL).join("claude-code");
        let strange = folder.join("strange.txt");
        fs::write(&strange, "no hook").expect("a file that does not read");
        let unread = folder.join(UNREAD);
        fs::create_dir(&unread).expect("the folder of the unread");
        let closed = testing::closed(&unread);
        let drained = drain(root, |_, _| Ok(())).expect("the pass goes to its end");
        drop(closed);
        let denied = io::ErrorKind::PermissionDenied;
        assert_eq!(
            (drained.taken, drained.unread, drained.left, drained.kept),
            (
                1,
                0,
                vec![(unread, denied)],
                vec![(strange.clone(), denied)]
            )
        );
        assert!(strange.exists(), "it stays in its place");
    }

    /// A scan that lists a folder again, where a pass wrote a segment that it read again under a
    /// new name meanwhile, gives each hook once (the re-check of #463, D1 and D2).
    #[test]
    fn a_scan_that_lists_a_folder_again_gives_each_hook_once() {
        let home = Home::new("spool-listed-again").expect("a home of the test");
        let root = home.folder().to_path_buf();
        let folder = root.join(SPOOL).join("claude-code");
        kept(&root, "claude-code", &stamp(1), &even(1));
        assert_eq!(sealed(&folder), None);
        for n in 2..=3 {
            kept(&root, "claude-code", &stamp(n), &even(n));
        }
        assert_eq!(sealed(&folder), None);
        let moved = || {
            once(|folder| {
                for segment in segments_of_the_drain(folder) {
                    let to = new_segment(folder).expect("a name of the drain");
                    if stamps_in(&segment) == [stamp(1)] {
                        fs::rename(&segment, to).expect("the segment of hook 1 moves");
                    } else {
                        fs::copy(&segment, to).expect("the segment of hooks 2 and 3 is copied");
                    }
                }
            })
        };
        testing::on_listed(Some(moved()));
        let seen = waiting(&root).expect("the spool reads");
        testing::on_listed(None);
        assert_eq!(
            seen.iter().map(|hook| hook.stamp).collect::<Vec<_>>(),
            [stamp(1), stamp(2), stamp(3)]
        );
        testing::on_listed(Some(moved()));
        let (_, given) = hand_until(
            &root,
            &stamp(9),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
        )
        .expect("the spool hands");
        testing::on_listed(None);
        assert_eq!(given, [stamp(1), stamp(2), stamp(3)]);
    }

    /// A file under its name of writing that no writer holds, as one that a writer that kept its
    /// frame apart left as it stopped between its write and its rename, or inside its write, is
    /// taken by a pass: its whole frame is taken, and what was cut short counted as torn; a file
    /// whose writer holds its lock is left to it (the re-check of #463, low d). The writer that
    /// stops lets go of its lock ([`let_go`]).
    #[test]
    fn a_pass_takes_what_a_writer_that_stopped_left_under_its_name_of_writing_and_no_more() {
        let home = Home::new("spool-salvaged").expect("a home of the test");
        let root = home.folder();
        kept(root, "claude-code", &stamp(1), &even(1));
        let folder = root.join(SPOOL).join("claude-code");
        let writing = |n: u8| folder.join(format!("{}.{SEGMENT}.new", stamp(n).text()));
        let frame = |n: u8| framed(&stamp(n), 0, &even(n)).expect("a frame");
        let mut whole = create_own_to_rename(&writing(2)).expect("a file kept apart");
        whole.write_all(&frame(2)).expect("a whole frame");
        drop(whole);
        let mut cut = create_own_to_rename(&writing(3)).expect("a file kept apart");
        cut.write_all(&frame(3)[..10]).expect("a frame cut short");
        drop(cut);
        let mut holder = Handle::new(create_own_to_rename(&writing(4)).expect("a file kept apart"));
        assert!(locked(&holder, Lock::Shared, false).expect("the lock"));
        holder.write_all(&frame(4)).expect("a whole frame");
        let pass = || {
            let mut taken = Vec::new();
            let drained = drain(root, |hook, body| {
                taken.push((hook.stamp, body.to_vec()));
                Ok(())
            })
            .expect("the spool drains");
            (taken, drained.gone.torn)
        };
        let (taken, torn) = pass();
        assert_eq!(taken, [(stamp(1), even(1)), (stamp(2), even(2))]);
        assert_eq!(torn, 1, "the frame cut short is counted as torn");
        assert_eq!(
            names(&folder),
            [format!("{}.{SEGMENT}.new", stamp(4).text())],
            "the file that its writer holds is left to it"
        );
        let_go(holder);
        assert_eq!(
            pass(),
            (vec![(stamp(4), even(4))], 0),
            "the file that its writer let go of is taken"
        );
        assert_eq!(names(&folder), Vec::<String>::new());
    }

    /// A writer that keeps its frame apart and finds its file taken by a pass between its create
    /// and its lock, as one that a writer that stopped left, makes a new one and writes its frame
    /// there, so that its frame goes into no file that a pass took (the re-check of #463, low d).
    #[test]
    fn a_writer_whose_file_a_pass_takes_before_its_lock_makes_a_new_one() {
        let home = Home::new("spool-taken-before-the-lock").expect("a home of the test");
        let root = home.folder();
        kept(root, "claude-code", &stamp(1), &even(1));
        testing::on_created(Some(once(|writing| {
            assert!(
                salvaged(writing).expect("the pass takes it"),
                "{}",
                writing.display()
            );
        })));
        testing::hold_opens(1);
        let apart = keep(root, "claude-code", &stamp(2), &even(2), &BOUND);
        testing::hold_opens(0);
        let creates = testing::creates();
        testing::on_created(None);
        assert!(matches!(apart, Ok(Kept::File(_))), "{apart:?}");
        assert_eq!(creates, 2, "the writer makes a new file");
        let mut taken = Vec::new();
        let drained = drain(root, |hook, body| {
            taken.push((hook.stamp, body.to_vec()));
            Ok(())
        })
        .expect("the spool drains");
        assert_eq!(taken, [(stamp(1), even(1)), (stamp(2), even(2))]);
        assert_eq!(drained.unread, 0, "{drained:?}");
        assert!(held(root).is_empty());
    }

    /// A pass that settles a segment whose name the drain gave again meanwhile would remove the
    /// hooks of the later file: the drain gives no name twice in a process, so the pass settles
    /// only the file that it read, whatever the order in which the system lists the files (the
    /// review of #463, F1; the re-check, low a).
    #[test]
    fn a_pass_never_settles_a_later_segment_under_the_name_of_one_that_it_read() {
        let home = Home::new("spool-name-again").expect("a home of the test");
        let root = home.folder().to_path_buf();
        let folder = root.join(SPOOL).join("claude-code");
        kept(&root, "claude-code", &stamp(1), &even(1));
        assert_eq!(sealed(&folder), None);
        let read = segment_of_the_drain(&folder);
        let mut later = None;
        drain(&root, |hook, _| {
            assert_eq!(hook.stamp, stamp(1));
            // A handing takes hook 1 and settles its segment, and the drain names a new one.
            let (handed, given) = hand_until(
                &root,
                &stamp(1),
                &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
            )
            .expect("the spool hands");
            assert_eq!(given, [stamp(1)]);
            handed
                .settle([Ok(())], &Asides::UNSEARCHED)
                .expect("the handing settles");
            kept(&root, "claude-code", &stamp(2), &even(2));
            assert_eq!(sealed(&folder), None);
            later = Some(segment_of_the_drain(&folder));
            Ok(())
        })
        .expect("the pass drains");
        assert_ne!(
            later,
            Some(read),
            "the drain gives the name of a segment once"
        );
        assert_eq!(
            held(&root),
            [stamp(2)],
            "the hook of the later segment stays"
        );
    }

    /// The name of the child of the test of a lease.
    #[cfg(target_os = "linux")]
    const LEASER_TEST: &str = "daemon::spool::tests::leaser";

    /// The variable that gives the child of the test of a lease its file.
    #[cfg(target_os = "linux")]
    const LEASER: &str = "HIVE_SPOOL_LEASER";

    /// The child of the test of a lease: it takes a lease of reading on the file that the test
    /// names, says whether the system gave it, and holds it until the test closes its input.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "a child of the test of a lease, which that test starts"]
    #[allow(
        unsafe_code,
        reason = "the calls of Linux that ignore a signal and take a lease on a file, which the standard library does not give"
    )]
    fn leaser() {
        use std::io::{Read as _, Write as _};
        use std::os::fd::AsRawFd as _;
        let Some(path) = std::env::var_os(LEASER) else {
            return;
        };
        let file = File::open(&path).expect("the file to lease");
        // The break of a lease is told to its holder with SIGIO, which ends a process that does not
        // ignore it.
        // SAFETY: the call changes what the process does with one signal, and touches no memory.
        unsafe { libc::signal(libc::SIGIO, libc::SIG_IGN) };
        // SAFETY: the descriptor is open through the call.
        let leased = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLEASE, libc::F_RDLCK) };
        let mut out = std::io::stdout().lock();
        if leased == 0 {
            writeln!(out, "LEASED").expect("the line goes to the test");
        } else {
            writeln!(out, "REFUSED {}", io::Error::last_os_error()).expect("the line goes");
        }
        out.flush().expect("the line goes to the test");
        let mut rest = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut rest);
        drop(file);
    }

    /// On Linux a writer that finds `open.log` under a lease of another program neither waits for
    /// that program nor drops its hook: its open does not wait (`O_NONBLOCK`), and it keeps its
    /// frame apart (the module doc, The appended file; the re-check of #463, low b). Where the
    /// system gives no lease, as a file system without them, the test says so and passes over it.
    #[cfg(target_os = "linux")]
    #[test]
    fn on_linux_a_writer_keeps_its_hook_apart_while_another_program_holds_a_lease_on_open_log() {
        use std::io::BufRead as _;
        let home = Home::new("spool-lease").expect("a home of the test");
        let root = home.folder();
        kept(root, "claude-code", &stamp(1), &even(1));
        let open = root.join(SPOOL).join("claude-code").join(OPEN);
        let mut child = Command::new(std::env::current_exe().expect("the test executable"))
            .args([LEASER_TEST, "--exact", "--ignored", "--nocapture"])
            .env(LEASER, &open)
            // A child writes its profile of coverage into the home, which the test removes.
            .env("LLVM_PROFILE_FILE", root.join("child-%p.profraw"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("a child starts");
        let said = std::io::BufReader::new(child.stdout.take().expect("its output"))
            .lines()
            .map_while(Result::ok)
            .find(|line| line.starts_with("LEASED") || line.starts_with("REFUSED"))
            .expect("the child says whether it holds the lease");
        let apart =
            (said == "LEASED").then(|| keep(root, "claude-code", &stamp(2), &even(2), &BOUND));
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        let Some(apart) = apart else {
            eprintln!("the system gives no lease here ({said}): the test passes over it");
            return;
        };
        assert!(matches!(apart, Ok(Kept::File(_))), "{apart:?}");
        assert_eq!(
            stamps_in(&open),
            [stamp(1)],
            "nothing is written into the file under the lease"
        );
        assert_eq!(held(root), [stamp(1), stamp(2)]);
    }

    /// On Windows the opens of the drain wait on no oplock that another program holds on a
    /// segment, as a program that scans files takes one: a pass leaves the segment to the next pass
    /// at once, and the handing asks again within its budget and ends at it (the re-check of #463,
    /// low e).
    #[cfg(windows)]
    #[test]
    fn on_windows_the_drain_waits_on_no_oplock_that_another_program_holds_on_a_segment() {
        let home = Home::new("spool-oplock").expect("a home of the test");
        let root = home.folder().to_path_buf();
        let folder = root.join(SPOOL).join("claude-code");
        kept(&root, "claude-code", &stamp(1), &even(1));
        assert_eq!(sealed(&folder), None);
        let oplock = crate::daemon::home::testing::oplock::hold(&segment_of_the_drain(&folder));
        let (told, heard) = mpsc::channel();
        let drained = root.clone();
        thread::spawn(move || {
            let pass = drain(&drained, |_, _| Ok(()))
                .map(|drained| (drained.taken, drained.left.len()))
                .map_err(|cut| cut.error.kind());
            let mut asking = Asking { held: 3, asked: 0 };
            let handed = hand_until(&drained, &stamp(9), &mut asking)
                .map(|(handed, given)| (handed.cut(), given))
                .map_err(|error| error.kind());
            let _ = told.send((pass, handed));
        });
        // A channel timeout, far past what a pass takes: only a drain that waits on the oplock
        // reaches it.
        let heard = heard.recv_timeout(WAIT);
        // The drain that waited, where the rule is broken, goes on once the oplock goes.
        drop(oplock);
        assert_eq!(
            heard,
            Ok((Ok((0, 1)), Ok((true, Vec::new())))),
            "the pass leaves the segment and the handing ends, both at once"
        );
        assert_eq!(held(&root), [stamp(1)]);
    }
}
