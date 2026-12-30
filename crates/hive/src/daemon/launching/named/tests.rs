//! The folder that a launch names, over the disk. The time is that of a clock that the test moves.

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::id::RANDOM_BYTES;
use hive_testkit::runner::home::Home;

use super::*;
use crate::daemon::home::testing::{is_owners_alone, let_others_write};
use crate::daemon::placing::world::link_to_folder;

const RULES: &str = "the module doc of crates/hive/src/daemon/launching/named.rs";

/// The home of a test, with what leaves folders there and what takes them.
struct Case {
    home: Home,
    clock: SimulatedClock,
    entropy: SeededEntropy,
    named: Named,
}

fn here() -> NodeId {
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    NodeId::new(at, [7; RANDOM_BYTES])
}

fn folder(text: &str) -> Folder {
    Folder::new(text.to_owned()).expect("a folder")
}

impl Case {
    fn new(label: &str) -> Self {
        let home = Home::new(label).expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = SimulatedClock::new(at);
        let named = Named::over(home.folder(), Arc::new(clock.clone()));
        Self {
            home,
            clock,
            entropy: SeededEntropy::new(3),
            named,
        }
    }

    fn keeps(&self, text: &str) -> Kept {
        let with = (&self.clock as &dyn Clock, &self.entropy as &dyn Entropy);
        keep(self.home.folder(), &folder(text), with).expect("the folder is left")
    }

    /// What a launch gets that names the folder `text`.
    fn takes(&self, text: &str) -> Option<String> {
        let folder = self.named.folder(folder(text).workspace(here()), here());
        folder.map(|folder| folder.as_str().to_owned())
    }

    fn passes(&self, millis: u64) {
        let by = hive_core::time::Duration::from_millis(millis).expect("a time");
        self.clock.advance(by);
    }

    fn files(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.home.folder().join(FOLDER)).expect("the folder");
        entries
            .map(|entry| entry.expect("an entry").path())
            .collect()
    }
}

/// A launch gets the text of the folder that it names, and that of no other one. What it took is gone, and what it
/// did not take is there for its own launch.
#[test]
fn a_launch_gets_the_folder_of_the_id_that_it_names_and_no_other() {
    let case = Case::new("named-by-the-id");
    assert_eq!(case.takes("/work/shop"), None, "nothing is left: {RULES}");
    let shop = case.keeps("/work/shop");
    let other = case.keeps("/work/other");
    is_owners_alone(&shop.0);
    assert_eq!(case.takes("/work/else"), None, "{RULES}");
    assert_eq!(case.files().len(), 2, "nobody took one: {RULES}");
    // The look before one launch may ask twice.
    for _ in 0..2 {
        assert_eq!(case.takes("/work/shop").as_deref(), Some("/work/shop"));
        assert_eq!(case.files(), std::slice::from_ref(&other.0), "{RULES}");
    }
    assert_eq!(case.takes("/work/other").as_deref(), Some("/work/other"));
    assert!(case.files().is_empty(), "{RULES}");
    // Another node has another id for the same text.
    let _more = case.keeps("/work/shop");
    let elsewhere = NodeId::new(case.clock.now(), [8; RANDOM_BYTES]);
    let named = folder("/work/away").workspace(elsewhere);
    assert_eq!(case.named.folder(named, here()), None, "{RULES}");
    drop((shop, other));
}

/// Two launches into one folder at once each get it, whichever comes first, and also where the first one takes both files.
#[test]
fn of_two_launches_at_once_neither_takes_the_folder_of_the_other() {
    let case = Case::new("named-by-two");
    let both = [case.keeps("/work/shop"), case.keeps("/work/shop")];
    assert_ne!(both[0].0, both[1].0, "each has its own file: {RULES}");
    let beside = case.keeps("/work/other");
    std::thread::scope(|scope| {
        let launches = ["/work/shop", "/work/other", "/work/shop"];
        let asked = launches.map(|text| (text, scope.spawn(|| case.takes(text))));
        for (text, asked) in asked {
            let given = asked.join().expect("it is asked");
            assert_eq!(given.as_deref(), Some(text), "{RULES}");
        }
    });
    drop((both, beside));
}

/// The command takes its file away once it has its answer, and what is older than a launch waits counts no more and
/// is removed, on the disk as in memory. So is a file of a time to come, which a clock that was set back leaves.
#[test]
fn what_a_launch_left_goes_with_its_answer_or_with_its_time() {
    let case = Case::new("named-for-a-time");
    drop(case.keeps("/work/shop"));
    assert!(case.files().is_empty(), "{RULES}");
    assert_eq!(case.takes("/work/shop"), None, "{RULES}");

    for (passes, counts) in [(STAYS_MS, true), (1, false)] {
        let left = case.keeps("/work/shop");
        case.passes(passes);
        if !counts {
            case.passes(STAYS_MS);
        }
        let given = case.takes("/work/shop").is_some();
        assert_eq!(given, counts, "after {passes} more: {RULES}");
        assert!(case.files().is_empty(), "{RULES}");
        drop(left);
        // What was taken is in memory for the same time, and no longer.
        case.passes(1);
        assert_eq!(case.takes("/work/shop"), None, "{RULES}");
    }

    let ahead = SimulatedClock::new(case.clock.now());
    ahead.advance(hive_core::time::Duration::from_millis(STAYS_MS + 1).expect("a time"));
    let with = (&ahead as &dyn Clock, &case.entropy as &dyn Entropy);
    let _of_later = keep(case.home.folder(), &folder("/work/shop"), with).expect("it is left");
    assert_eq!(case.takes("/work/shop"), None, "{RULES}");
    assert!(case.files().is_empty(), "{RULES}");
}

/// Whoever leaves many leaves no more than the bound, and the newest count. The same holds for what is in memory.
#[test]
fn no_more_than_the_bound_is_kept() {
    let case = Case::new("named-bound");
    let more = MOST + 6;
    let left: Vec<Kept> = (0..more)
        .map(|n| {
            case.passes(1);
            case.keeps(&format!("/work/{n}"))
        })
        .collect();
    assert_eq!(case.files().len(), more, "the premise");
    assert_eq!(case.takes("/work/none"), None, "{RULES}");
    assert_eq!(case.files().len(), MOST, "{RULES}");
    let given = (0..more).filter(|n| case.takes(&format!("/work/{n}")).is_some());
    assert_eq!(given.collect::<Vec<_>>(), (6..more).collect::<Vec<_>>());
    drop(left);

    let same: Vec<Kept> = (0..more).map(|_| case.keeps("/work/shop")).collect();
    for _ in 0..3 {
        assert!(case.takes("/work/shop").is_some(), "{RULES}");
        assert!(lock_of(&case.named) <= MOST, "{RULES}");
    }
    drop(same);
}

/// What is no file of a launch hides none, however much of it lies in the folder, and stays there.
#[test]
fn what_is_no_file_of_a_launch_hides_none() {
    let case = Case::new("named-behind-others");
    drop(case.keeps("/work/first"));
    let at = case.home.folder().join(FOLDER);
    for n in 0..2 * LISTED {
        fs::write(at.join(format!("another-{n}")), "/work/another").expect("a file");
    }
    // Many, since the system lists a folder in an order of its own.
    let named: Vec<String> = (0..16).map(|n| format!("/work/shop-{n}")).collect();
    let kept: Vec<Kept> = named.iter().map(|named| case.keeps(named)).collect();
    for named in &named {
        assert_eq!(case.takes(named).as_ref(), Some(named), "{RULES}");
    }
    drop(kept);
    assert_eq!(case.files().len(), 2 * LISTED, "{RULES}");
}

fn lock_of(named: &Named) -> usize {
    let taken = named.taken.lock().unwrap_or_else(PoisonError::into_inner);
    taken.len()
}

/// A file that another user may write is not read, and neither is one behind a link or in a folder behind one, one
/// with too much in it, one that is no text of a folder, one whose name says no time, and one that is still being
/// written. The one that holds is read all the same.
#[test]
fn only_a_file_of_the_user_alone_is_read_and_no_link_is_followed() {
    let case = Case::new("named-own");
    let written = |text: &[u8]| {
        let kept = case.keeps("/work/any");
        write_own(&kept.0, text).expect("a file of the test");
        kept
    };
    let open = case.keeps("/work/open");
    let_others_write(&open.0);
    let long = written(&vec![b'a'; BYTES + 1]);
    let no_text = written(&[0xff, 0xfe]);
    let no_folder = written(b"");
    let at = case.home.folder().join(FOLDER);
    write_own(&at.join("shop"), b"/work/no-name").expect("a file of the test");
    let half = case.keeps("/work/half");
    let beside = PathBuf::from(format!("{}.new", half.0.display()));
    fs::rename(&half.0, &beside).expect("the file of a writer that is at it");
    #[cfg(unix)]
    let linked = {
        let linked = case.keeps("/work/linked");
        let aside = case.home.folder().join("aside");
        fs::rename(&linked.0, &aside).expect("the file is moved");
        std::os::unix::fs::symlink(&aside, &linked.0).expect("a link");
        assert_eq!(case.takes("/work/linked"), None, "{RULES}");
        linked
    };
    for text in ["/work/open", "/work/no-name", "/work/half", "/work/any"] {
        assert_eq!(case.takes(text), None, "{text}: {RULES}");
    }
    assert!(beside.exists(), "its writer moves it: {RULES}");
    let own = case.keeps("/work/shop");
    assert_eq!(case.takes("/work/shop").as_deref(), Some("/work/shop"));
    case.passes(STAYS_MS + 1);
    assert_eq!(case.takes("/work/half"), None, "{RULES}");
    assert_eq!(
        case.files(),
        [at.join("shop")],
        "none of them stays: {RULES}"
    );
    drop((open, long, no_text, no_folder, half, own));
    #[cfg(unix)]
    drop(linked);

    // A link stands in the place of the folder: nothing is read there, and nothing is written.
    let case = Case::new("named-behind-a-link");
    let away = case.home.folder().join("away");
    fs::create_dir(&away).expect("a folder of the test");
    let kept = case.keeps("/work/shop");
    let name = kept.0.file_name().expect("a name").to_owned();
    fs::rename(&kept.0, away.join(&name)).expect("the file is moved");
    let at = case.home.folder().join(FOLDER);
    fs::remove_dir(&at).expect("the folder goes");
    link_to_folder(&away, &at);
    assert_eq!(case.takes("/work/shop"), None, "{RULES}");
    let with = (&case.clock as &dyn Clock, &case.entropy as &dyn Entropy);
    let refused = keep(case.home.folder(), &folder("/work/other"), with);
    let refused = refused.map(drop).expect_err("a link lies there");
    assert_eq!(refused.kind(), io::ErrorKind::NotADirectory, "{RULES}");
    let names: Vec<_> = fs::read_dir(&away)
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(names, [name], "what lies behind the link stays: {RULES}");
}
