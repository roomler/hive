//! What a read of a conversation needs of the file that holds it, apart from which file that is
//! and who may write it.
//!
//! A [`Shelf`] opens the transcript of a session or of a worker ([`Key`]) for one look: the reader
//! opens, reads and lets go, and holds no file between two looks. A [`Glance`] costs less and tells
//! whether there is something to look for. In the daemon the shelf is the importer of transcripts, which
//! has bound each session to one file and judges it before and after each read
//! (`crate::import::find`). A test puts files of its own on one.
//!
//! Each thing that can go wrong is a reason of the contract ([`UnreadWhy`]), since each is said to
//! the person in the same way. None names a path.

use core::fmt;
use std::time::SystemTime;

use hive_api::contract::transcripts::UnreadWhy;
use hive_core::id::{AgentId, ExternalId, SessionId};

use crate::import::folders::Looks;

/// Whose transcript is read. A request names the ids of Hive alone, and the harness's own id of the
/// session comes from the log.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    /// The session.
    pub session: SessionId,
    /// The harness's own id of it.
    pub harness_id: ExternalId,
    /// The in-session worker of it whose own transcript is read, or `None` for the session's.
    pub worker: Option<AgentId>,
}

/// The name by which a cursor is of this transcript and of no other.
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.worker {
            None => write!(f, "{}", self.session),
            Some(worker) => write!(f, "{} {worker}", self.session),
        }
    }
}

/// Where the transcripts stand.
pub trait Shelf: Send + Sync {
    /// Opens the transcript of `key` for one look, or says why there is none to read. The rights of
    /// its folders are judged with what `looks` keeps of the accounts of the system.
    fn open<'a>(&self, key: &Key, looks: &'a Looks) -> Result<Look<'a>, UnreadWhy>;

    /// What tells that the transcript of `key` changed, without a judgement and without a byte of
    /// it, or `None` where only [`Shelf::open`] tells.
    fn glance(&self, key: &Key) -> Option<Glance>;
}

/// What a glance at a transcript finds. Nothing is shown by its word: who may write the file, and
/// what stands in it, a look finds out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Glance {
    /// The offset from which its lines may be shown, as in a [`Look`].
    pub from: u64,
    /// How long the file is.
    pub length: u64,
    /// When it was last written, where the system tells it.
    pub modified: Option<SystemTime>,
}

/// One look at one transcript, open as long as this lives.
pub struct Look<'a> {
    /// The file.
    pub file: Box<dyn Bytes + 'a>,
    /// The offset from which its lines may be shown: what lies before it, another account may have
    /// written.
    pub from: u64,
}

/// The bytes of one open file.
pub trait Bytes {
    /// How long it is now.
    fn length(&self) -> Result<u64, UnreadWhy>;

    /// The bytes from `at`, at most `most` of them and none past the end of the file.
    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy>;
}

/// The bytes from `at` to `end`, or `None` where the file ends before.
pub fn between(file: &dyn Bytes, at: u64, end: u64) -> Result<Option<Vec<u8>>, UnreadWhy> {
    let whole = length(at, end);
    let mut bytes = Vec::new();
    while bytes.len() < whole {
        let more = file.read_at(at + count(bytes.len()), whole - bytes.len())?;
        if more.is_empty() {
            return Ok(None);
        }
        if bytes.is_empty() {
            bytes = more;
        } else {
            bytes.extend_from_slice(&more);
        }
    }
    Ok(Some(bytes))
}

/// How many bytes lie from `at` to `end`: none where `end` is not after `at`. No stretch that is
/// read is longer than memory holds, since each caller bounds it.
pub fn length(at: u64, end: u64) -> usize {
    usize::try_from(end.saturating_sub(at)).unwrap_or(usize::MAX)
}

/// A length in memory as an offset.
pub fn count(len: usize) -> u64 {
    u64::try_from(len).unwrap_or(u64::MAX)
}
