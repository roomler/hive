//! The points at which the kill test stops a child process: every point of an append, of a group of
//! the writer, of a copy of the journal, of the opening, of a roll-up and of a write of rows. Each is a call of
//! [`reached`] in the code of the store, compiled in its tests alone.
//!
//! A child of the kill test is the test executable of this crate, started again with the test
//! `sqlite::kill::child` and the variable [`PARK_AT`]. At the visit of the point that the variable
//! names, it writes `parked <point>` on its standard output and waits for a message that never
//! comes, so it stands still at that point until the test has the system end it. A process that
//! the system ends there is one that a crash ended there: nothing after the point ran.
//!
//! A test in this process counts the visits of a point on its own thread ([`visits`]), so that it
//! counts what the store did, such as the copies that an opening wrote, and not how long it took. Or it
//! has its thread run something at a point ([`once_at`]).

use std::cell::RefCell;
use std::io::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The variable that names the point and the visit at which a child parks: `<point>:<visit>`,
/// the visit counted from 1.
pub const PARK_AT: &str = "HIVE_KILL_PARK_AT";

/// A point of the code of the store.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Point {
    /// A group of the writer has begun its transaction.
    GroupBegun,
    /// A batch has its savepoint.
    BatchMarked,
    /// A text of the batch is read, and nothing of it is written.
    TextRead,
    /// The start of a run has claimed its name.
    NameClaimed,
    /// A difference is recorded.
    DifferenceRecorded,
    /// The row of a change is written.
    ChangeWritten,
    /// What the replaced change stated is kept, and its row removed.
    OldMoved,
    /// The row of an event is written.
    EventWritten,
    /// The counts of the batch are written.
    CountsWritten,
    /// The savepoint of a batch is released.
    BatchReleased,
    /// The group is about to commit.
    Committing,
    /// The group committed, and no caller was answered.
    Committed,
    /// Every caller of the group was answered.
    Answered,
    /// A claim by `Writer::claim` is written.
    ClaimWritten,
    /// The file of a body is written and synced under a name of its own.
    BodyWritten,
    /// The file of a body is moved onto its name.
    BodyMoved,
    /// An opening: a look at the file ends, and its connection is still open.
    AnewLooked,
    /// The first look called the file damaged, and the second is not made yet.
    AnewSeen,
    /// The second look called it damaged too, and nothing was written yet.
    AnewAgain,
    /// Nothing speaks against a new file, and it has no row yet.
    AnewBegun,
    /// The new file of a damaged store is written, checked and synced under a name of its own.
    AnewWritten,
    /// The damaged file has its second name, and its journal still the first one.
    AnewNamed,
    /// The damaged file and its journal have their second names, and the new one is not moved onto the first.
    AnewKept,
    /// The new file has the name of the damaged one.
    AnewMoved,
    /// The copy before a migration is written and synced under a name of its own, and not moved
    /// onto its name.
    CopyWritten,
    /// The copy before a migration is whole under its name.
    Copied,
    /// Every missing migration ran, and the transaction is about to commit.
    Migrated,
    /// The held events are read again and marked as this build reads them, their names
    /// claimed, and the mark of this build's kinds written.
    Reread,
    /// The summary of a roll-up is written.
    SummaryWritten,
    /// The steps of a roll-up are removed.
    StepsRemoved,
    /// The rows of folded groups that one call gave are written, and not committed.
    RowsWritten,
    /// The opening after an unclean stop sweeps the folder of the bodies.
    Swept,
    /// A pass of the checkpointer copied frames of the journal into the database file, and did
    /// not sync the file where a commit came during the pass.
    JournalCopied,
    /// The checkpointer synced the database file after a pass that copied a part of the journal.
    FileSynced,
    /// The writer copied the rest of the journal itself after a group, and no group started the
    /// journal again.
    WriterCopied,
}

impl Point {
    /// Every point: those of an append, then those of a claim, a put, the opening, a roll-up and a
    /// write of rows, and the sweep of the bodies.
    pub const ALL: &[Self] = &[
        Self::GroupBegun,
        Self::BatchMarked,
        Self::TextRead,
        Self::NameClaimed,
        Self::DifferenceRecorded,
        Self::ChangeWritten,
        Self::OldMoved,
        Self::EventWritten,
        Self::CountsWritten,
        Self::BatchReleased,
        Self::Committing,
        Self::Committed,
        Self::Answered,
        Self::ClaimWritten,
        Self::BodyWritten,
        Self::BodyMoved,
        Self::AnewLooked,
        Self::AnewSeen,
        Self::AnewAgain,
        Self::AnewBegun,
        Self::AnewWritten,
        Self::AnewNamed,
        Self::AnewKept,
        Self::AnewMoved,
        Self::CopyWritten,
        Self::Copied,
        Self::Migrated,
        Self::Reread,
        Self::SummaryWritten,
        Self::StepsRemoved,
        Self::RowsWritten,
        Self::Swept,
        Self::JournalCopied,
        Self::FileSynced,
        Self::WriterCopied,
    ];

    /// The points of an append, in the order in which an append of a new event and of one that
    /// replaces another passes them.
    pub const APPEND: &[Self] = &[
        Self::GroupBegun,
        Self::BatchMarked,
        Self::TextRead,
        Self::NameClaimed,
        Self::DifferenceRecorded,
        Self::ChangeWritten,
        Self::OldMoved,
        Self::EventWritten,
        Self::CountsWritten,
        Self::BatchReleased,
        Self::Committing,
        Self::Committed,
        Self::Answered,
    ];

    /// The points of a copy of the journal beside appends: a pass of the checkpointer, its sync of
    /// the database file, and the writer's own copy.
    pub const COPY: &[Self] = &[Self::JournalCopied, Self::FileSynced, Self::WriterCopied];

    /// The name of the point, as [`PARK_AT`] names it.
    pub fn name(self) -> String {
        format!("{self:?}")
    }
}

/// Where this process parks: the point and the visit, read once from [`PARK_AT`].
fn park_at() -> Option<(String, u64)> {
    static AT: OnceLock<Option<(String, u64)>> = OnceLock::new();
    AT.get_or_init(|| {
        let value = std::env::var(PARK_AT).ok()?;
        let (point, visit) = value.split_once(':')?;
        Some((point.to_owned(), visit.parse().ok()?))
    })
    .clone()
}

/// The visits of the point that this process parks at.
static VISITS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The visits of each point on this thread, by its place in [`Point::ALL`].
    static VISITED: RefCell<[u64; Point::ALL.len()]> = const { RefCell::new([0; Point::ALL.len()]) };
}

/// What a test has this thread run at a point.
type At = (Point, Box<dyn FnOnce()>);

thread_local! {
    static ONCE: RefCell<Option<At>> = const { RefCell::new(None) };
}

/// Runs `run` at the next visit of a point on this thread.
pub fn once_at(point: Point, run: impl FnOnce() + 'static) {
    ONCE.set(Some((point, Box::new(run))));
}

/// The visits of a point on this thread, since the thread began.
pub fn visits(point: Point) -> u64 {
    let at = Point::ALL.iter().position(|each| *each == point);
    VISITED.with_borrow(|visited| at.map_or(0, |at| visited[at]))
}

/// Marks that the code of the store reached a point, and counts the visit on this thread
/// ([`visits`]). In a child of the kill test, it parks at the visit that [`PARK_AT`] names.
pub fn reached(point: Point) {
    if let Some(at) = Point::ALL.iter().position(|each| *each == point) {
        VISITED.with_borrow_mut(|visited| visited[at] += 1);
    }
    if let Some((_, run)) = ONCE.with_borrow_mut(|once| once.take_if(|(at, _)| *at == point)) {
        run();
    }
    let Some((at, visit)) = park_at() else {
        return;
    };
    if point.name() != at || VISITS.fetch_add(1, Ordering::SeqCst) + 1 != visit {
        return;
    }
    let mut output = std::io::stdout().lock();
    let _ = writeln!(output, "parked {at}");
    let _ = output.flush();
    drop(output);
    // A message that never comes: the sender lives as long as the wait.
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let _ = never.recv();
}
