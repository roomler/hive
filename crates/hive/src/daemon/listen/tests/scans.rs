//! The scans of the definition files over a home that goes under its daemon.

use std::path::Path;
use std::sync::atomic::AtomicUsize;

use hive_core::id::{NodeId, PersonId};
use hive_core::time::Duration as Span;
use hive_registry::file::Disk as FilesOnDisk;
use hive_registry::version::SCAN_EVERY_MS;
use hive_store::ingest::Home;
use hive_store::ingest::places::Disk;

use super::*;
use crate::daemon::defined::Watching;

/// The scans of the files of a home, on a clock of the test.
struct Scans {
    watching: Watching,
    clock: Arc<SimulatedClock>,
}

impl Scans {
    fn of(home: &Path) -> Self {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(at));
        let ids = Home {
            node: NodeId::new(at, [0x11; RANDOM_BYTES]),
            person: PersonId::new(at, [0x12; RANDOM_BYTES]),
            unfiled: ProjectId::new(at, [0x13; RANDOM_BYTES]),
        };
        let (files, places) = (Arc::new(FilesOnDisk), Arc::new(Disk));
        let time = Arc::clone(&clock) as Arc<dyn Clock>;
        let watching = Watching::load(home, ids, time, files, places, None);
        Self { watching, clock }
    }

    /// What the next scan gives the hub, which reads the confirmed `folders` first. The home is the daemon's at the
    /// first `stood` looks, and another's from then on.
    fn next(&mut self, folders: Option<&[PathBuf]>, stood: usize) -> Option<Scan> {
        (self.clock).advance(Span::from_millis(SCAN_EVERY_MS).expect("an interval"));
        let looks = AtomicUsize::new(0);
        let stands: Stands = Arc::new(move || looks.fetch_add(1, Ordering::SeqCst) < stood);
        scanned_at_home(&mut self.watching, folders, None, &stands)
    }
}

/// Writes `text` into the file `name` of `folder`, and makes the folders above it.
fn declare(folder: &Path, name: &str, text: &str) {
    let file = name
        .split('/')
        .fold(folder.to_owned(), |file, part| file.join(part));
    fs::create_dir_all(file.parent().expect("a folder")).expect("the folders of the file");
    fs::write(&file, text).expect("a file of the test");
}

/// The id of the `number`th project.
fn id(number: u8) -> String {
    format!("id = \"019af463-8f9b-700{number}-8203-040506070809\"\n")
}

/// What a scan read is taken only where the home was the daemon's before the scan and after it, since the files
/// may be those of another home by then.
#[test]
fn nothing_is_taken_of_a_scan_in_which_the_home_went() {
    let home = TestHome::new("scan-of-another").expect("a home of the test");
    let tagged = |times: usize| {
        let text = format!("{}tags = [\"{}\"]\n", id(1), "web".repeat(times));
        declare(home.folder(), "projects/shop/project.toml", &text);
    };
    tagged(1);
    let mut scans = Scans::of(home.folder());
    for stood in 0..=2 {
        tagged(stood + 2);
        let scan = scans.next(None, stood);
        assert_eq!(scan.is_some(), stood == 2, "it stood at {stood} looks");
        if let Some(Scan { defined, said, .. }) = scan {
            assert!(defined.is_some() && said.len() == 1, "{said:?}");
        }
    }
}

/// The folders that the person confirmed are read, and those of the projects looked at again, only for a home that is
/// the daemon's.
#[test]
fn no_confirmed_folder_is_read_or_looked_at_for_a_home_that_went() {
    let test = TestHome::new("folders-of-another").expect("a home of the test");
    // By no link, as the folder for temporary files is one on macOS: a listed folder that comes behind a link leads
    // elsewhere than it did, and that is said.
    let folder = fs::canonicalize(test.folder()).expect("the folder of the test");
    let [home, shop, work] = ["home", "shop", "work"].map(|name| folder.join(name));
    fs::create_dir_all(shop.join(".git")).expect("a repository");
    let named = format!("{}name = \"shop\"\n", id(2));
    declare(&shop, ".hive/project.toml", &named);
    declare(&home, "inbox.toml", "[[rule]]\nname = \"asks\"\nask = {}\n");
    let kept = format!("{}\n[[workspace]]\npath = '{}'\n", id(1), work.display());
    declare(&home, "projects/kept/project.toml", &kept);
    let mut scans = Scans::of(&home);
    let confirmed = std::slice::from_ref(&shop);
    // Whether a file changed, and whether a folder came or went.
    let mut news = |folders: Option<&[PathBuf]>, stood| {
        let scan = scans.next(folders, stood)?;
        Some((scan.defined.is_some(), scan.looked.is_some()))
    };

    assert_eq!(news(Some(confirmed), 0), None);
    let quiet = Some((false, false));
    assert_eq!(news(None, 2), quiet, "the folder was not read");
    assert_eq!(news(Some(confirmed), 2), Some((true, false)));

    fs::create_dir(&work).expect("the folder of a project comes");
    assert_eq!(news(None, 2), quiet, "nobody confirmed the rules");
    assert_eq!(news(Some(&[]), 2), Some((false, true)));
    fs::remove_dir(&work).expect("the folder goes");
    assert_eq!(news(Some(&[]), 1), None, "the home went after the look");
}

/// No scan comes after one that panicked, so the daemon says what that means. One that the end of the serving stopped says
/// nothing.
#[test]
fn a_scan_that_panicked_is_the_last_one_and_that_is_said() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let said = |ends: fn(&tokio::task::JoinHandle<()>)| {
        let scan = runtime.spawn(async { panic!("the scan of the test") });
        ends(&scan);
        let ended = runtime.block_on(scan).expect_err("it ended");
        no_more_scans(&ended)
    };
    let line = said(|_| ()).expect("it is said");
    assert!(line.contains("until the daemon starts again"), "{line}");
    assert_eq!(said(tokio::task::JoinHandle::abort), None);
}

/// A session waits for the next scan, as its checkout is back. The scan runs at once, whatever its interval says, and the drain is
/// woken behind it.
#[test]
fn a_scan_that_somebody_waits_for_runs_at_once_and_the_drain_behind_it() {
    let home = TestHome::new("scan-that-is-wanted").expect("a home of the test");
    let mut started = started(&home);
    let watching = started.watching.take().expect("it watches the files");
    let rounds = watching.rounds();
    let (tick, woken) = mpsc::sync_channel(1);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    runtime.spawn(scan_on_the_clock(
        watching,
        Arc::new(|| true),
        tick,
        None,
        Arc::clone(&started.hub),
        Diagnostics::new().0,
    ));
    rounds.asks();
    assert_eq!(woken.recv_timeout(WAIT), Ok(()), "nobody waits any more");
    runtime.shutdown_background();
}
