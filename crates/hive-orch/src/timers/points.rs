//! The points at which the kill test of the timers stops a child process: every point of setting,
//! firing and cancelling a timer. Each is a call of [`reached`] in the turn of a test's daemon
//! ([`super::port::turn`]), which runs the driver over a store on disk; the points inside the
//! store's own append are the store's kill test (B08).
//!
//! A child is the test executable of this crate, started again with the test `timers::kill::child`
//! and the variable [`PARK_AT`]. At the visit of the point that the variable names, it writes
//! `parked <point>` on its standard output and waits for a message that never comes, so it stands
//! still at that point until the test has the system end it.

use std::cell::RefCell;
use std::io::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The variable that names the point and the visit at which a child parks: `<point>:<visit>`, the
/// visit counted from 1.
pub const PARK_AT: &str = "HIVE_TIMER_PARK_AT";

/// A point of setting, firing or cancelling a timer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Point {
    /// A look has its steps, and no batch of it went to the store.
    Looked,
    /// A batch that sets timers goes to the store.
    SetSent,
    /// The store committed a batch that sets timers, and the book has not read it.
    SetCommitted,
    /// The job of a firing asked outside, and no answer came.
    AskedOutside,
    /// The job of a firing is done, and the batch of its firing did not go to the store.
    JobDone,
    /// A batch of a firing goes to the store.
    FiredSent,
    /// The store committed a batch of a firing, and the book has not read it.
    FiredCommitted,
    /// A batch that cancels timers goes to the store.
    CancelSent,
    /// The book has read every batch of the look.
    Read,
}

impl Point {
    /// Every point, in the order of a look.
    pub const ALL: &[Self] = &[
        Self::Looked,
        Self::SetSent,
        Self::SetCommitted,
        Self::AskedOutside,
        Self::JobDone,
        Self::FiredSent,
        Self::FiredCommitted,
        Self::CancelSent,
        Self::Read,
    ];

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

/// Whether this process parked at its point.
static PARKED: AtomicBool = AtomicBool::new(false);

/// Whether this process parked at its point and stands still there.
pub fn parked() -> bool {
    PARKED.load(Ordering::SeqCst)
}

thread_local! {
    /// The points that the turns on this thread reached, in the order they reached them.
    static PASSED: RefCell<Vec<Point>> = const { RefCell::new(Vec::new()) };
}

/// The points that the turns on this thread reached since the thread began, in their order.
pub fn passed() -> Vec<Point> {
    PASSED.with_borrow(Clone::clone)
}

/// Marks that the turn reached a point, in the order of the points on this thread ([`passed`]):
/// a child parks there at the visit that [`PARK_AT`] names.
pub fn reached(point: Point) {
    PASSED.with_borrow_mut(|passed| passed.push(point));
    let Some((at, visit)) = park_at() else {
        return;
    };
    if point.name() != at || VISITS.fetch_add(1, Ordering::SeqCst) + 1 != visit {
        return;
    }
    PARKED.store(true, Ordering::SeqCst);
    let mut output = std::io::stdout().lock();
    let _ = writeln!(output, "parked {at}");
    let _ = output.flush();
    drop(output);
    // A message that never comes: the sender lives as long as the wait.
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let _ = never.recv();
}
