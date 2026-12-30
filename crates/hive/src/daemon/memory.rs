//! The memory that the daemon lets go, given back to the system.
//!
//! The start reads the whole log and folds as it goes, a rebuild holds the projections twice, and a
//! fold lets whole sessions go. The C library of Linux (glibc) keeps the pages of what a program
//! frees for what the program takes next, but for those at the top of a heap. So a daemon that rests
//! after its start kept up to 2 GB that it did not use, and the system put them into the swap, with
//! pages of the projections among them. The next fold read those back one at a time: a step of the
//! fold took 0.3 s with its memory in place, and 3 to 9 s without.
//!
//! So the daemon asks the library to give back what is free ([`give_back`]):
//! - **Once the daemon serves** (`listen.rs`), and at once, while the free pages are still in memory,
//!   as the call reads the lists of what is free. The first answer waits for it, for 0.4 to 0.7 s
//!   over a log of 1.8 million events.
//! - **On a tick of the ends that counts**, where a group folded or a rebuild ended, well or not, since
//!   the last time ([`Hub::lets_go`]): once a minute at the most, however many ticks come back to back.
//!
//! No later tick asks for what the start let go: over a log of 1.8 million events the call at the
//! serving took the process from 2,148 to 386 MiB, and one a minute after it gave 30 MiB more.
//!
//! The call holds no lock of the daemon and runs on a thread that may block. It takes the lock of
//! each heap of the library in turn, for as long as it works on that heap, and what allocates there
//! waits for it, the taking of a hook too: 0.05 to 0.9 s in all under load. So no tick asks for it where
//! nothing was let go, and one small group that folded is enough for a tick to ask.
//!
//! # On Windows
//!
//! The heap that Windows gives a program by itself keeps such pages too, and no call has it give them
//! back: of 1,845 MiB of small blocks, of which one in 200 was still held, 1,762 MiB stayed after
//! `HeapSetInformation` with `HeapOptimizeResources` and `HeapCompact`. So a daemon held for weeks
//! what its start took for some minutes, and in the soak what stood before the first fold, which grew
//! with the pace of the hooks. The segment heap gives them back, and a program gets it by its manifest
//! alone (`build.rs`): `HeapCreate` with the flag for it made one of the old kind on Windows 11. Of the
//! same blocks it kept 209 MiB, by itself and within 5 s. Of 637 MiB it kept 611 for the 25 s that
//! were waited, and 74 within 66 ms of being asked. So the daemon asks there at the same times as on
//! Linux.
//!
//! On macOS nothing is asked: what stays there was not measured apart.
//!
//! [`Hub::lets_go`]: super::hub::Hub::lets_go

use std::sync::Arc;

/// What gives the memory that the daemon let go back to the system: [`give_back`], or what a test
/// counts.
pub(super) type GivesBack = Arc<dyn Fn() + Send + Sync>;

/// Has the C library give the pages that are free back to the system.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(
    unsafe_code,
    reason = "the call of glibc that gives free pages back, which the standard library does not give"
)]
pub(super) fn give_back() {
    // SAFETY: `malloc_trim` is given no pointer, reads and changes nothing but the library's own
    // lists of what is free, under its own locks, and may be called from any thread at any time.
    // What it says, whether it gave anything back, decides nothing here.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Has each heap of the process give the pages that are free back to the system, which the segment
/// heap does (the module doc, On Windows). Whether Windows took the call decides nothing here.
#[cfg(windows)]
pub(super) fn give_back() {
    let _ = asked();
}

/// Asks each heap of the process for the pages that are free, and says whether Windows took the call.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the call of Windows that gives free pages back, which the standard library does not give"
)]
fn asked() -> bool {
    use windows_sys::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    use windows_sys::Win32::System::SystemServices::{
        HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
    };

    let asks = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
        Flags: 0,
    };
    // SAFETY: no heap is named, which this class of information takes for every heap of the
    // process; the information lives through the call and its length is its own. The heaps give back
    // free pages alone, under their own locks.
    let took = unsafe {
        HeapSetInformation(
            std::ptr::null_mut(),
            HeapOptimizeResources,
            (&raw const asks).cast(),
            size_of_val(&asks),
        )
    };
    took != 0
}

/// Asks for nothing, as the module doc says.
#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
pub(super) fn give_back() {}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use hive_testkit::nightly::usage::resident_of_status;

    use super::super::hub::testing::hub_with;
    use super::super::hub::{Given, Hub};

    const MIB: u64 = 1024 * 1024;

    /// The resident memory of this process, in bytes.
    fn resident() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").expect("the status is read");
        resident_of_status(&status).expect("it names the resident memory")
    }

    /// Small blocks that are free below one that is held stay in the process until the daemon gives
    /// them back, by the call that its hub holds. The tests that run beside this one take and free
    /// far less than the half that is left to them here.
    #[test]
    fn what_was_let_go_leaves_the_process() {
        let hubbed = hub_with(7, |parts, token| {
            let given = Given {
                token: Some(token),
                ..Given::default()
            };
            Hub::with(parts, given)
        });
        let mut blocks: Vec<Box<[u8; 512]>> = (0..512 * 2 * 1024)
            .map(|n: u32| Box::new([n.to_le_bytes()[0]; 512]))
            .collect();
        let last = blocks.pop().expect("a block");
        let with = resident();
        drop(blocks);
        let without = resident();
        (hubbed.hub.gives_back)();
        let given = resident();
        drop(last);
        println!(
            "resident with the blocks {} MiB, once they are free {} MiB, given back {} MiB",
            with / MIB,
            without / MIB,
            given / MIB
        );
        assert!(
            given + 256 * MIB < with,
            "of 512 MiB let go, the process still holds {} MiB of {} MiB: give_back in crates/hive/src/daemon/memory.rs",
            given / MIB,
            with / MIB
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    /// Windows refuses the call where the class, the version or the length of what it asks is wrong,
    /// and nobody would hear of it. What the call gives back is measured by the soak of the night: a
    /// program gets the segment heap by its manifest alone (`tests/daemon/manifest.rs`), and a test
    /// has none.
    #[test]
    fn windows_takes_the_call_that_gives_free_pages_back() {
        assert!(super::asked(), "{}", std::io::Error::last_os_error());
    }
}
