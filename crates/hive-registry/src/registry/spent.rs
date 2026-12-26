//! What is read of one checkout: its files in a fixed order, up to a bound on all of them together.
//!
//! A hook waits while the files of the checkout that its session starts in are read, and whoever wrote the
//! repository decides how many there are. So a checkout has a bound over its files together, beside the
//! bounds of each file: [`CHECKOUT_FILES`] files, [`CHECKOUT_BYTES`] bytes and [`CHECKOUT_ENTRIES`] entries. The files
//! are read in the order of [`super::load::list`], those of a name of their own first, until those that
//! were read reach one of the three. Each file after that is not read, and counts as one that does not load:
//! it has an error that names the bound, it keeps the last definition that it gave, and where it gave none
//! it gives none now. So a bound leaves out no file in silence.
//!
//! The file that reaches the bound in bytes or in entries is read, so that a checkout may go past those two
//! by the bounds of one file. A file counts with what it holds whether it loads or not, since a file that is
//! refused took its time as well, and with [`crate::place::MOST_ENTRIES`] at the most. Its bytes are those of
//! its text, in which each line ends in one character, so that a checkout whose lines end in CR LF leaves out
//! the same files. It counts at a scan as it does at the first reading, also where the scan passes over it, so
//! that the same files are left out.
//!
//! The files of a name of their own, as `project.toml`, are few in each scope and fit into the bound
//! together, whatever stands beside them. A test holds that over every kind (`tests/checkout.rs`).
//!
//! The home and the projects that are kept there are the person's own, and no hook waits for them. They have
//! no bound but those of each file and of the walk ([`crate::file::MOST_FILES`]).

use crate::file::Root;
use crate::place;

/// The most definition files that are read of a checkout.
pub const CHECKOUT_FILES: usize = 512;
/// The bytes of definition files after which no more is read of a checkout.
pub const CHECKOUT_BYTES: usize = 4_194_304;
/// The entries of definition files, their keys and the items of their lists together, after which no more is
/// read of a checkout.
pub const CHECKOUT_ENTRIES: usize = 65_536;

/// How much one file held when it was read last.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Weight {
    bytes: usize,
    entries: usize,
}

impl Weight {
    /// The weight of a file of so many bytes, in which its reader met so many entries.
    pub(super) fn of(bytes: usize, entries: usize) -> Self {
        Self {
            bytes,
            entries: entries.min(place::MOST_ENTRIES),
        }
    }
}

/// What the files that were read of a root hold together.
#[derive(Debug)]
pub(super) struct Spent {
    is_bounded: bool,
    files: usize,
    weight: Weight,
}

impl Spent {
    /// Nothing read yet of a root.
    pub(super) fn of(root: &Root) -> Self {
        Self {
            is_bounded: root.in_repository(),
            files: 0,
            weight: Weight::default(),
        }
    }

    /// Counts a file that was read.
    pub(super) fn take(&mut self, weight: Weight) {
        self.files += 1;
        self.weight.bytes += weight.bytes;
        self.weight.entries += weight.entries;
    }

    /// Why the next file is not read, in the words of its problem, where the files before it reached a
    /// bound.
    pub(super) fn over(&self) -> Option<String> {
        if !self.is_bounded {
            None
        } else if self.files >= CHECKOUT_FILES {
            Some(format!(
                "the file is not read: the {CHECKOUT_FILES} definition files before it are the most that are read of a checkout"
            ))
        } else if self.weight.bytes >= CHECKOUT_BYTES {
            Some(format!(
                "the file is not read: the definition files before it reach the {CHECKOUT_BYTES} bytes together after which no more is read of a checkout"
            ))
        } else if self.weight.entries >= CHECKOUT_ENTRIES {
            Some(format!(
                "the file is not read: the definition files before it reach the {CHECKOUT_ENTRIES} keys and items of lists together after which no more is read of a checkout"
            ))
        } else {
            None
        }
    }
}
