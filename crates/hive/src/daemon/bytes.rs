//! The bytes that a copy of a value takes on the heap, as the allocator of the tests of this crate
//! counts them on the thread that makes the copy, so that a test of a projection holds that a
//! folded group leaves no byte of itself (`open.rs`, What it forgets): the copy of a projection
//! that forgot the group takes as many bytes as the copy of one that never saw it.
//!
//! A copy holds what its value holds, and no more: each node of a map as the map stands, and the
//! length of a vector or a string, not its spare capacity. The count is of one thread, so tests
//! that run beside it on other threads change nothing of it.

#![allow(
    unsafe_code,
    reason = "an allocator that counts what one thread allocates, the one way to measure the bytes that a value holds on the heap"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    /// Whether this thread counts.
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    /// The bytes that this thread allocated while it counted.
    static TAKEN: Cell<usize> = const { Cell::new(0) };
    /// The bytes that this thread gave back while it counted.
    static GIVEN: Cell<usize> = const { Cell::new(0) };
}

/// Adds `bytes` to `sum` where this thread counts. A thread that is being torn down counts
/// nothing: its cells are gone, and `try_with` fails.
fn add(sum: &'static std::thread::LocalKey<Cell<usize>>, bytes: usize) {
    if COUNTING.try_with(Cell::get).unwrap_or(false) {
        let _ = sum.try_with(|sum| sum.set(sum.get().wrapping_add(bytes)));
    }
}

/// The allocator of the system, which counts what the thread that counts takes and gives back.
struct Counted;

// SAFETY: every call goes to the allocator of the system with what it was given, and what it gives
// back is what the system gave. The count writes cells of the calling thread alone, which hold no
// value that allocates.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as the caller of `alloc` promised.
        let block = unsafe { System.alloc(layout) };
        if !block.is_null() {
            add(&TAKEN, layout.size());
        }
        block
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as the caller of `alloc_zeroed` promised.
        let block = unsafe { System.alloc_zeroed(layout) };
        if !block.is_null() {
            add(&TAKEN, layout.size());
        }
        block
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: as the caller of `dealloc` promised.
        unsafe { System.dealloc(block, layout) };
        add(&GIVEN, layout.size());
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: as the caller of `realloc` promised.
        let moved = unsafe { System.realloc(block, layout, size) };
        if !moved.is_null() {
            add(&GIVEN, layout.size());
            add(&TAKEN, size);
        }
        moved
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

/// The bytes that a copy of `value` takes on the heap.
pub(crate) fn of_copy<T: Clone>(value: &T) -> usize {
    TAKEN.with(|taken| taken.set(0));
    GIVEN.with(|given| given.set(0));
    COUNTING.with(|counting| counting.set(true));
    let copy = value.clone();
    COUNTING.with(|counting| counting.set(false));
    drop(copy);
    TAKEN.with(Cell::get).saturating_sub(GIVEN.with(Cell::get))
}

#[test]
fn a_copy_takes_the_bytes_of_what_it_holds() {
    assert_eq!(of_copy(&0_u64), 0, "a value of no heap takes none");
    let mut spare: Vec<u64> = Vec::with_capacity(64);
    spare.extend([1, 2, 3]);
    assert_eq!(
        of_copy(&spare),
        3 * size_of::<u64>(),
        "a copy of a vector takes its length and not its spare capacity"
    );
    let empty: std::collections::BTreeMap<u64, u64> = std::collections::BTreeMap::new();
    let one: std::collections::BTreeMap<u64, u64> = [(1, 1)].into();
    assert_eq!(of_copy(&empty), 0, "an empty map takes no node");
    assert!(of_copy(&one) > 0, "a map of one entry takes a node");
}
