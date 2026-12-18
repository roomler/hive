//! The tests of the node runner, each part in a file of its own. They live inside `src/nodes/`
//! because the folders `tests/` and `fixtures/` of the crate are another block's.
//!
//! No test reaches a real carrier or a real node.

mod cells;
mod landscape;

use std::path::{Path, PathBuf};

/// The root of the checkout.
pub(super) fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            Path::to_path_buf,
        )
}
