//! The wipe of a [`Secret`] at its drop and where its bytes are given away, seen by the allocator of
//! the tests of this crate: it watches one block of memory, and when that block is given back it
//! reads whether every byte of it, the spare capacity too, is zero.

#![allow(
    unsafe_code,
    reason = "an allocator that reads a block as it is given back, the one way to see that a value was wiped before its memory was freed"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use super::Secret;

/// The allocator of the system, which reads the watched block as it is given back.
struct Watching;

/// The address of the watched block, or zero for none.
static WATCHED: AtomicUsize = AtomicUsize::new(0);

/// What the watched block held as it was given back.
static FREED: AtomicU8 = AtomicU8::new(NOT_YET);

/// Held by the test that watches, since one block is watched at a time.
static ONE: Mutex<()> = Mutex::new(());

const NOT_YET: u8 = 0;
const ZERO: u8 = 1;
const NOT_ZERO: u8 = 2;

// SAFETY: every call goes to the allocator of the system with what it was given. `dealloc` reads
// the block before it is given back, while it is still allocated, `layout.size()` bytes, all of
// which the test wrote before.
unsafe impl GlobalAlloc for Watching {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as the caller of `alloc` promised.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ptr as usize == WATCHED.load(Ordering::SeqCst) {
            // SAFETY: the block is allocated, of `layout.size()` bytes, each written by the test.
            let block = unsafe { core::slice::from_raw_parts(ptr, layout.size()) };
            let held = if block.iter().all(|byte| *byte == 0) {
                ZERO
            } else {
                NOT_ZERO
            };
            FREED.store(held, Ordering::SeqCst);
            WATCHED.store(0, Ordering::SeqCst);
        }
        // SAFETY: as the caller of `dealloc` promised.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static WATCHING: Watching = Watching;

/// Takes the bytes of a secret out and wipes them as far as they go, as whoever takes them does. Nothing of the value
/// is left behind their end then, where the end of its first place stood.
#[test]
fn a_secret_that_is_given_away_leaves_nothing_behind_its_end() {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut bytes = vec![0xa5_u8; 256];
    bytes.drain(..56);
    assert_eq!((bytes.len(), bytes.capacity()), (200, 256));
    let at = bytes.as_ptr() as usize;
    let mut given = Secret::new(bytes).into_bytes();
    assert_eq!(given, [0xa5; 200]);
    assert_eq!(given.as_ptr() as usize, at, "it is no copy");
    given.fill(0);
    FREED.store(NOT_YET, Ordering::SeqCst);
    WATCHED.store(at, Ordering::SeqCst);
    drop(given);
    assert_eq!(
        FREED.load(Ordering::SeqCst),
        ZERO,
        "the memory of the value is all zero as it is freed"
    );
}

#[test]
fn a_secret_is_wiped_with_its_spare_capacity_before_its_memory_is_freed() {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    // Every byte of the block is written, and the value holds the first 200 of them, so the
    // last 56 are its spare capacity.
    let mut bytes = vec![0xa5_u8; 256];
    bytes.truncate(200);
    assert_eq!(bytes.capacity(), 256);
    let secret = Secret::new(bytes);
    FREED.store(NOT_YET, Ordering::SeqCst);
    secret.expose(|bytes| WATCHED.store(bytes.as_ptr() as usize, Ordering::SeqCst));
    drop(secret);
    assert_eq!(
        FREED.load(Ordering::SeqCst),
        ZERO,
        "the memory of the value is all zero as it is freed"
    );
}
