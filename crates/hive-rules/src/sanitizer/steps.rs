//! The steps that the function takes over the bytes of a text, for the tests that hold its work without
//! a clock.

use std::cell::Cell;

thread_local! {
    static TAKEN: Cell<usize> = const { Cell::new(0) };
    static MOST: Cell<usize> = const { Cell::new(usize::MAX) };
}

/// Counts `steps`, and fails the test once they are more than it allows.
pub(super) fn count(steps: usize) {
    let taken = TAKEN.get().saturating_add(steps);
    TAKEN.set(taken);
    let most = MOST.get();
    assert!(taken <= most, "{taken} steps, and {most} are allowed");
}

/// Gives what `run` gives, which may take `most` steps.
pub(super) fn within<T>(most: usize, run: impl FnOnce() -> T) -> T {
    TAKEN.set(0);
    MOST.set(most);
    let gave = run();
    MOST.set(usize::MAX);
    gave
}
