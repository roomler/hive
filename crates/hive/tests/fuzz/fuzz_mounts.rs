//! The fuzz target `mounts`: a table of mount points as a node of Linux gives it in
//! `/proc/self/mountinfo` (`hive_core::place::mounts::Mounts::read`), and the source of a folder
//! under it. Any table is read without a panic: a line that does not read is left out.

use hive_core::place::mounts::Mounts;

/// Reads `data` as a table of mount points, and asks it for the source of a few folders.
pub fn fuzz(data: &[u8]) {
    let table = String::from_utf8_lossy(data);
    let mounts = Mounts::read(&table);
    for folder in ["/", "/home/dev/work", "/srv", "relative", ""] {
        let _ = mounts.source(folder);
    }
    for mount in mounts.mounts() {
        let _ = format!("{mount:?}");
    }
}

#[cfg(test)]
#[test]
fn the_seeds_are_read_without_a_panic() {
    hive_testkit::nightly::seeds::play(file!(), fuzz);
}
