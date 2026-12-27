//! The scans of the definition files while a folder gives no answer (the module doc of `defined.rs`): neither the
//! other files nor the places of the other runs wait for it.

use std::path::PathBuf;

use hive_registry::file::{Disk as FilesOnDisk, Files, Item, Stamp, Standing};
use hive_store::ingest::Home;
use hive_store::ingest::places::Disk as PlacesOnDisk;

use super::*;
use crate::daemon::defined::Watching;
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::in_time::InTime;
use crate::daemon::listen::scan_on_the_clock;
use crate::daemon::parts::stays;

/// Where the rules are stated.
const SCANS: &str = "the module doc of crates/hive/src/daemon/defined.rs";

/// The files of the disk, of which a question at or below `silent` waits until the test drops what it holds.
struct Silent {
    silent: Mutex<Option<PathBuf>>,
    began: Mutex<mpsc::Sender<()>>,
    goes: Arc<Mutex<()>>,
}

impl Silent {
    fn is_silent(&self, path: &Path) -> bool {
        let silent = lock(&self.silent);
        silent.as_ref().is_some_and(|at| path.starts_with(at))
    }

    fn asked(&self, path: &Path) {
        if self.is_silent(path) {
            let _ = lock(&self.began).send(());
            drop(lock(&self.goes));
        }
    }
}

impl Files for Silent {
    fn items(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
        self.asked(folder);
        FilesOnDisk.items(folder)
    }

    fn stamp(&self, file: &Path) -> std::io::Result<Option<Stamp>> {
        self.asked(file);
        FilesOnDisk.stamp(file)
    }

    fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.asked(file);
        FilesOnDisk.read(file)
    }

    fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.asked(path);
        FilesOnDisk.canonical(path)
    }

    fn entries(&self, folder: &Path) -> std::io::Result<Vec<Item>> {
        self.asked(folder);
        FilesOnDisk.entries(folder)
    }

    fn standing(&self, path: &Path) -> std::io::Result<Standing> {
        self.asked(path);
        FilesOnDisk.standing(path)
    }

    fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.asked(file);
        FilesOnDisk.read_here(file)
    }
}

/// How long a question is waited for: not at all where nobody answers it, and however busy the machine is where
/// somebody does.
fn waits(is_silent: bool) -> core::time::Duration {
    if is_silent {
        core::time::Duration::ZERO
    } else {
        core::time::Duration::from_secs(60)
    }
}

/// The definition files of the home of `played`, read through `files`, on its clock.
fn watching(played: &Played, files: Arc<dyn Files>) -> Watching {
    let at = played.clock.now();
    let ids = Home {
        node: NodeId::new(at, [0x11; RANDOM_BYTES]),
        person: hive_core::id::PersonId::new(at, [0x12; RANDOM_BYTES]),
        unfiled: ProjectId::new(at, [0x13; RANDOM_BYTES]),
    };
    let clock = Arc::clone(&played.clock) as Arc<dyn Clock>;
    let home = played.home.home.folder();
    Watching::load(home, ids, clock, files, Arc::new(PlacesOnDisk), None)
}

/// Moves the clock from scan to scan until `queue` holds a line with `words`.
fn is_said(clock: &SimulatedClock, queue: &Queue, words: &str) -> bool {
    let interval = Duration::from_millis(hive_registry::version::SCAN_EVERY_MS);
    let interval = interval.expect("an interval");
    let mut said = String::new();
    let (_never, waits) = mpsc::channel::<()>();
    for _ in 0..200 {
        clock.advance(interval);
        said += &queue.taken();
        if said.contains(words) {
            return true;
        }
        let _ = waits.recv_timeout(core::time::Duration::from_millis(50));
    }
    false
}

/// The place of a run lies in a folder that never answers, as on a drive that hangs. A file that the person changes
/// meanwhile is taken all the same.
#[test]
fn the_files_are_scanned_while_the_folder_of_a_run_gives_no_answer() {
    let mut played = played(Homely::new("scans-beside-a-place"), Some(Level::Enforce));
    let (began, begins) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let ground = Ground {
        registry: Mutex::new(played.home.registry()),
        home: played.home.home.folder().to_owned(),
        asked: Arc::clone(&played.asked),
        worktree: None,
    };
    let placing = played.hubbed.hub.placing.as_mut();
    placing.expect("the hub places workers").grounds = Arc::new(Halts {
        ground,
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    });
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": OTHER,
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let watching = watching(&played, Arc::new(FilesOnDisk));
    let Played {
        hubbed,
        clock,
        home,
        ..
    } = played;
    let (diagnostics, queue) = Diagnostics::new();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build();
    let runtime = runtime.expect("a runtime");
    let hub = Arc::new(Mutex::new(hubbed.hub));
    runtime.spawn(scan_on_the_clock(watching, stays(), None, hub, diagnostics));
    begins.recv_timeout(WITHIN).expect("the folder is asked");
    home.writes(
        "projects/till/project.toml",
        &world::declares(3, "name = \"till\"\n"),
    );
    let is_said = is_said(&clock, &queue, "the definition files changed");
    let _ = go.send(());
    runtime.shutdown_background();
    assert!(is_said, "{SCANS}");
}

/// The place of one run gives no answer, and the reading goes on to the others. The place is being read until it
/// answers, so whoever waits for the places hears of it, and no other reading asks it again.
#[test]
fn a_place_without_an_answer_holds_up_no_other_place() {
    let mut played = played(Homely::new("scans-the-places"), Some(Level::Enforce));
    let (began, begins) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let ground = Ground {
        registry: Mutex::new(played.home.registry()),
        home: played.home.home.folder().to_owned(),
        asked: Arc::clone(&played.asked),
        worktree: None,
    };
    let placing = played.hubbed.hub.placing.as_mut();
    let placing = placing.expect("the hub places workers");
    placing.grounds = Arc::new(Halts {
        ground,
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    });
    lock(&placing.unlearned).asking(InTime::within(|path| waits(path.ends_with("other"))));
    for (session, folder) in [("s2", OTHER), ("s3", "/work/zoo")] {
        played.session = session;
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": folder,
            "source": "startup",
            "model": model("opus").as_str(),
        }));
    }
    let learns = |played: &Played| {
        let learning = played.hubbed.hub.learns_ahead();
        learning.map(|learning| learning.learns())
    };
    let reads = |played: &Played| {
        let placing = played.hubbed.hub.placing.as_ref();
        let reads = lock(&placing.expect("the hub places workers").unlearned).reads();
        reads.map(|(folder, _)| folder.as_str().to_owned())
    };
    assert_eq!(learns(&played), Some(None), "{SCANS}");
    begins.recv_timeout(WITHIN).expect("the folder is asked");
    let asked = played.asked.load(Ordering::SeqCst);
    assert_eq!(learns(&played), Some(None), "{SCANS}");
    assert_eq!(
        played.asked.load(Ordering::SeqCst),
        asked,
        "each other place was asked: {SCANS}"
    );
    assert!(begins.try_recv().is_err(), "nobody asks it again: {SCANS}");
    assert!(
        reads(&played).is_some_and(|folder| folder.ends_with("other")),
        "{SCANS}"
    );
    go.send(()).expect("the reading waits");
    let (_never, waits) = mpsc::channel::<()>();
    for _ in 0..3_000 {
        if reads(&played).is_none() {
            break;
        }
        let _ = waits.recv_timeout(core::time::Duration::from_millis(10));
    }
    assert_eq!((reads(&played), learns(&played)), (None, None), "{SCANS}");
}

/// A checkout that the registry has gives no answer any more. The other files are scanned all the same, what the
/// checkout defined stands meanwhile, and once it answers its changes are taken as well.
#[test]
fn the_other_files_are_scanned_while_a_checkout_gives_no_answer() {
    let played = played(Homely::new("scans-beside-a-checkout"), Some(Level::Enforce));
    let beside =
        hive_testkit::runner::home::Home::new("scans-silent").expect("a folder of the test");
    let checkout = std::fs::canonicalize(beside.folder()).expect("it is there");
    let declares = |tag: &str| {
        let file = checkout.join(".hive").join("project.toml");
        std::fs::create_dir_all(checkout.join(".hive")).expect("a folder of the test");
        let text = world::declares(7, &format!("name = \"away\"\ntags = [\"{tag}\"]\n"));
        std::fs::write(file, text).expect("a file of the test");
    };
    declares("one");
    let (began, begins) = mpsc::channel();
    let goes = Arc::new(Mutex::new(()));
    let files = Arc::new(Silent {
        silent: Mutex::default(),
        began: Mutex::new(began),
        goes: Arc::clone(&goes),
    });
    let hangs = Arc::clone(&files);
    let asks = InTime::within(move |path| waits(hangs.is_silent(path)));
    let watching = watching(&played, Arc::clone(&files) as _).asking(asks);
    watching.read_folders(std::slice::from_ref(&checkout));
    let Played {
        hubbed,
        clock,
        home,
        ..
    } = played;
    let (diagnostics, queue) = Diagnostics::new();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .build();
    let runtime = runtime.expect("a runtime");
    let hub = Arc::new(Mutex::new(hubbed.hub));
    let scans = scan_on_the_clock(watching, stays(), None, Arc::clone(&hub), diagnostics);
    let silence = lock(&goes);
    *lock(&files.silent) = Some(checkout.clone());
    runtime.spawn(scans);
    begins.recv_timeout(WITHIN).expect("the checkout is asked");
    home.writes(
        "projects/till/project.toml",
        &world::declares(3, "name = \"till\"\n"),
    );
    let changed = "the definition files changed";
    let beside = is_said(&clock, &queue, changed);
    *lock(&files.silent) = None;
    drop(silence);
    let answers = is_said(&clock, &queue, "answers again");
    declares("two");
    let after = is_said(&clock, &queue, changed);
    runtime.shutdown_background();
    assert_eq!((beside, answers, after), (true, true, true), "{SCANS}");
}
