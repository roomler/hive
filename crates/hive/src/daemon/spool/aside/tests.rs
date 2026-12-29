//! The folder of the unread by itself: what a refused hook leaves there, what leaves nothing, and
//! when what lies there goes. The values are invented, and the time is given.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;

use super::super::super::home::{make_own_folder, write_own};
use super::super::super::stamp::{SEED_BYTES, Stamp};
use super::super::{
    BOUND, Bound, Kept, OPEN, SPOOL, Spooled, Taking, UNREAD, bytes_of, drain_batched, keep,
    waiting,
};
use super::{
    Aside, Asides, Drained, Gone, KEPT_DAYS, LEAST, MASKED, MOST, asides, count_of, is_link,
    let_go, links,
};
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

mod back;

/// The time of the tests, in milliseconds.
const NOW: i64 = 1_893_484_800_000;

/// A day, in milliseconds.
const DAY: i64 = 24 * 60 * 60 * 1000;

fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis).expect("a time")
}

fn stamp(n: u8) -> Stamp {
    Stamp {
        at: at(NOW + i64::from(n) * 1000),
        seed: [n; SEED_BYTES],
    }
}

/// The spool of a harness in a home of a test.
struct Spool {
    home: Home,
    folder: PathBuf,
}

impl Spool {
    fn new(name: &str) -> Self {
        let home = Home::new(name).expect("a home of the test");
        let folder = home.folder().join(SPOOL).join("claude-code");
        for made in [home.folder(), &home.folder().join(SPOOL), &folder] {
            make_own_folder(made).expect("a folder of the spool");
        }
        Self { home, folder }
    }

    fn keep(&self, n: u8, body: &str) {
        let kept = keep(
            self.home.folder(),
            "claude-code",
            &stamp(n),
            body.as_bytes(),
            &BOUND,
        );
        kept.expect("a hook is kept");
    }

    /// Writes `bytes` into the folder of the unread under `name`, as of `days` before [`NOW`].
    fn lay(&self, name: &str, bytes: &[u8], days: i64) {
        let unread = self.folder.join(UNREAD);
        make_own_folder(&unread).expect("the folder of the unread");
        write_own(&unread.join(name), bytes).expect("a file set aside");
        let since = u64::try_from(NOW - days * DAY).expect("a time after 1970");
        File::options()
            .write(true)
            .open(unread.join(name))
            .and_then(|file| file.set_modified(UNIX_EPOCH + Duration::from_millis(since)))
            .expect("the time of the file is set");
    }

    /// A pass whose take refuses every hook for what it holds.
    fn pass(&self, asides: &Asides<'_>) -> Drained {
        let refused = |_: &Spooled, _: &[u8]| {
            let why = io::Error::new(io::ErrorKind::InvalidData, "it does not read");
            (Taking::<()>::Now(Err(why)), ())
        };
        drain_batched(
            self.home.folder(),
            4,
            asides,
            refused,
            |(), ()| Ok(()),
            |_, _| {},
        )
        .expect("the pass drains")
    }

    /// The files of the folder of the unread with what they hold, in the order of their names.
    fn aside(&self) -> Vec<(String, Vec<u8>)> {
        let Ok(files) = fs::read_dir(self.folder.join(UNREAD)) else {
            return Vec::new();
        };
        let mut aside: Vec<(String, Vec<u8>)> = files
            .map(|file| {
                let file = file.expect("a file").path();
                let name = file
                    .file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned();
                (name, fs::read(&file).expect("the file reads"))
            })
            .collect();
        aside.sort();
        aside
    }

    fn names(&self) -> Vec<String> {
        self.aside().into_iter().map(|(name, _)| name).collect()
    }

    /// The segments of the harness.
    fn segments(&self) -> Vec<PathBuf> {
        let files = fs::read_dir(&self.folder).expect("the folder of the harness");
        let names = files.map(|file| file.expect("a file").path());
        let mut segments: Vec<PathBuf> = names
            .filter(|file| file.extension().is_some_and(|ending| ending == "seg"))
            .collect();
        segments.sort();
        segments
    }
}

/// A link that comes into the place of the folder while a text is searched: nothing is written behind it,
/// and the hook stays in the spool.
#[test]
fn a_link_that_comes_during_the_search_is_seen() {
    for earlier in [false, true] {
        let elsewhere = Home::new("aside-during-elsewhere").expect("a folder of a person");
        let spool = Spool::new("aside-during");
        if earlier {
            let file = spool.folder.join(format!("{}.hook", stamp(1).text()));
            write_own(&file, VALUE.as_bytes()).expect("a file of the earlier form");
        } else {
            spool.keep(1, VALUE);
        }
        let unread = spool.folder.join(UNREAD);
        let masks = |bytes: &[u8]| {
            if !bytes.is_empty() && !is_link(&unread) {
                link_to_folder(elsewhere.folder(), &unread);
            }
            Some(bytes.to_vec())
        };
        let drained = spool.pass(&Asides {
            masks: &masks,
            now: Some(at(NOW)),
        });
        let stays = Drained {
            stay: 1,
            ..Drained::default()
        };
        assert_eq!(drained, stays, "{earlier}");
        assert!(is_link(&unread), "the link came during the search");
        let behind = fs::read_dir(elsewhere.folder()).expect("the folder lists");
        assert_eq!(behind.count(), 0, "{earlier}");
        let hooks = waiting(spool.home.folder()).expect("the spool reads");
        assert_eq!(hooks.len(), 1, "{earlier}");
    }
}

/// What stays in the spool counts for its bound, though each pass renames the file that the writers
/// append to.
#[test]
fn what_stays_in_the_spool_counts_for_its_bound() {
    let spool = Spool::new("aside-bound");
    let bound = Bound { bytes: 4_000 };
    let closed = Asides {
        masks: &|_| None,
        now: None,
    };
    let mut stay = 0;
    for n in 0..60 {
        let home = spool.home.folder();
        let kept = keep(home, "claude-code", &stamp(n), &[b'x'; 200], &bound);
        let kept = kept.expect("the spool is written");
        stay += u64::from(matches!(kept, Kept::File(_)));
        assert_eq!(spool.pass(&closed).stay, stay);
        assert!(bytes_of(&spool.folder).expect("it lists") <= bound.bytes);
    }
    assert!((10..60).contains(&stay), "{stay}");
    let hooks = waiting(spool.home.folder()).expect("the spool reads");
    assert_eq!(hooks.len() as u64, stay);
}

/// A link at `link` to the folder `target`: a junction on Windows, which each user may make.
fn link_to_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("the link is made");
    #[cfg(windows)]
    {
        // `mklink` reads a `/` as the start of a switch, so each path is written with the separator
        // of the system alone.
        let made = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link.components().collect::<PathBuf>())
            .arg(target.components().collect::<PathBuf>())
            .output()
            .expect("mklink runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// What searches with `sanitizer`, at the time `now`.
fn by<T>(sanitizer: &HomeSanitizer, now: i64, run: impl FnOnce(&Asides<'_>) -> T) -> T {
    run(&Asides {
        masks: &|bytes| sanitizer.input(bytes),
        now: Some(at(now)),
    })
}

fn holds(bytes: &[u8], word: &str) -> bool {
    bytes
        .windows(word.len())
        .any(|part| part == word.as_bytes())
}

/// A hook that is refused lies aside with the handle in the place of the value, in whatever form the
/// value stands in it.
#[test]
fn a_refused_hook_lies_aside_without_its_values() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-masked");
    let escaped = format!("\\u{:04x}{}", VALUE.as_bytes()[0], &VALUE[1..]);
    let inner = serde_json::json!({ "said": VALUE }).to_string();
    let bodies = [
        format!("not JSON, and {VALUE}"),
        serde_json::json!({ "tool_response": inner }).to_string(),
        format!(r#"{{"tool_response":"{escaped}"}}"#),
    ];
    for (n, body) in (1..).zip(&bodies) {
        spool.keep(n, body);
    }
    // A file of the form of earlier builds, and one that is no hook.
    write_own(
        &spool.folder.join(format!("{}.hook", stamp(4).text())),
        VALUE.as_bytes(),
    )
    .expect("a file of the earlier form");
    write_own(&spool.folder.join("letter.txt"), VALUE.as_bytes()).expect("a file that is none");
    let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
    assert_eq!((drained.unread, drained.gone), (5, Gone::default()));
    let aside = spool.aside();
    assert_eq!(aside.len(), 5, "{:?}", spool.names());
    for (name, bytes) in &aside {
        assert!(name.starts_with(MASKED), "{name}");
        assert!(holds(bytes, HANDLE), "{name} holds no handle");
        for form in [VALUE, &escaped] {
            assert!(!holds(bytes, form), "{name} holds a value");
        }
    }
    let waiting = waiting(spool.home.folder()).expect("the spool reads");
    assert!(waiting.is_empty(), "{waiting:?}");
}

/// While nothing can search it, what is refused stays in the spool as it is, and nothing is set
/// aside. The first pass that can search takes it up again.
#[test]
fn what_is_refused_stays_in_the_spool_until_it_can_be_searched() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-closed");
    spool.keep(1, VALUE);
    spool.keep(2, VALUE);
    let file = spool.folder.join(format!("{}.hook", stamp(3).text()));
    write_own(&file, VALUE.as_bytes()).expect("a file of the earlier form");
    write_own(&spool.folder.join("letter.txt"), b"a letter").expect("a file that is none");
    spool.lay("old.hook", VALUE.as_bytes(), 1);
    let closed = Asides {
        masks: &|_| None,
        now: Some(at(NOW)),
    };
    for _ in 0..2 {
        let stays = Drained {
            stay: 4,
            ..Drained::default()
        };
        assert_eq!(spool.pass(&closed), stays);
    }
    assert_eq!(spool.names(), ["old.hook"]);
    let stamps: Vec<Stamp> = waiting(spool.home.folder())
        .expect("the spool reads")
        .iter()
        .map(|hook| hook.stamp)
        .collect();
    assert_eq!(stamps, [stamp(1), stamp(2), stamp(3)]);
    assert!(spool.folder.join("letter.txt").exists());
    assert_eq!(by(&sanitizer, NOW, |asides| spool.pass(asides)).unread, 4);
    assert_eq!(spool.names().len(), 5, "{:?}", spool.names());
    assert!(spool.aside().iter().all(|(_, bytes)| !holds(bytes, VALUE)));
}

/// A hook that a crash cut is counted with its length, once, and leaves no byte.
#[test]
fn torn_bytes_leave_a_count_and_no_file() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-torn");
    spool.keep(1, VALUE);
    let open = spool.folder.join(OPEN);
    let whole = fs::read(&open).expect("the file of the spool");
    let cut = whole.len() - 6;
    fs::write(&open, &whole[..cut]).expect("the file is cut");
    let gone = Gone {
        torn: 1,
        torn_bytes: cut as u64,
        ..Gone::default()
    };
    let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
    assert_eq!((drained.unread, drained.gone), (0, gone));
    assert_eq!(
        by(&sanitizer, NOW, |asides| spool.pass(asides)),
        Drained::default()
    );
    assert_eq!(spool.names(), Vec::<String>::new());
    assert_eq!(
        Gone::read(&spool.folder),
        gone,
        "a pass after it leaves the count"
    );
    // A count that begins with another word is none of this build.
    fs::write(count_of(&spool.folder), "another 1 2 3 4\n").expect("a count");
    assert_eq!(Gone::read(&spool.folder), Gone::default());
}

/// A file goes once it lies there for more than a week, and no sooner.
#[test]
fn a_file_goes_after_a_week() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-week");
    spool.lay("masked-a.hook", b"seven", KEPT_DAYS);
    spool.lay("masked-b.hook", b"six", KEPT_DAYS - 1);
    let gone = |files, bytes| Gone {
        files,
        bytes,
        ..Gone::default()
    };
    let pass = |now| by(&sanitizer, now, |asides| spool.pass(asides)).gone;
    assert_eq!(pass(NOW), gone(0, 0), "a week is not over yet");
    assert_eq!(pass(NOW + 1), gone(1, 5));
    assert_eq!(spool.names(), ["masked-b.hook"]);
    assert_eq!(
        pass(NOW - 30 * DAY),
        gone(0, 0),
        "a clock that was set back"
    );
    assert_eq!(pass(NOW + DAY + 1), gone(1, 3));
    assert_eq!(spool.names(), Vec::<String>::new());
    assert_eq!(Gone::read(&spool.folder), gone(2, 8), "both are counted");
}

/// Where the folder holds too much, the oldest go, until it holds no more than it may.
#[test]
fn the_oldest_go_where_the_folder_holds_too_much() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-size");
    let quarter = vec![b'a'; usize::try_from(MOST / 4).expect("a length")];
    // The names do not stand in the order of the age.
    for (name, days) in [
        ("masked-a.hook", 1),
        ("masked-b.hook", 4),
        ("masked-c.hook", 3),
        ("masked-e.hook", 2),
    ] {
        spool.lay(name, &quarter, days);
    }
    let pass = || by(&sanitizer, NOW, |asides| spool.pass(asides)).gone;
    assert_eq!(pass(), Gone::default(), "the folder holds what it may");
    spool.lay("masked-d.hook", &quarter, 2);
    assert_eq!((pass().files, pass().files), (1, 0));
    assert_eq!(
        spool.names(),
        [
            "masked-a.hook",
            "masked-c.hook",
            "masked-d.hook",
            "masked-e.hook"
        ]
    );
}

/// Many small files come to an end as well, though their bytes are few.
#[test]
fn a_small_file_counts_as_the_least() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-small");
    let rest = vec![b'a'; usize::try_from(MOST - LEAST).expect("a length")];
    spool.lay("masked-a.hook", &rest, 2);
    spool.lay("masked-b.hook", b"b", 1);
    let pass = || by(&sanitizer, NOW, |asides| spool.pass(asides)).gone;
    assert_eq!(pass(), Gone::default(), "the folder holds what it may");
    spool.lay("masked-c.hook", b"c", 1);
    assert_eq!(pass().files, 1);
    assert_eq!(spool.names(), ["masked-b.hook", "masked-c.hook"]);
}

/// Of several small files no more go than have to.
#[test]
fn no_more_small_files_go_than_have_to() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-smalls");
    let rest = vec![b'a'; usize::try_from(MOST - 2 * LEAST).expect("a length")];
    spool.lay("masked-a.hook", &rest, 1);
    for (name, days) in [
        ("masked-b.hook", 2),
        ("masked-c.hook", 4),
        ("masked-d.hook", 3),
    ] {
        spool.lay(name, b"small", days);
    }
    let gone = by(&sanitizer, NOW, |asides| spool.pass(asides)).gone;
    assert_eq!((gone.files, gone.bytes), (1, 5));
    let left = ["masked-a.hook", "masked-b.hook", "masked-d.hook"];
    assert_eq!(spool.names(), left);
}

/// What was set aside while the clock stood ahead lies there from the first pass after it was set right:
/// it does not outlive its week, and it is not the last to go.
#[test]
fn a_time_later_than_now_counts_as_now() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-ahead");
    spool.lay("masked-a.hook", b"ahead", -3650);
    let pass = |now| by(&sanitizer, now, |asides| spool.pass(asides)).gone.files;
    assert_eq!(pass(NOW), 0);
    assert_eq!(pass(NOW + KEPT_DAYS * DAY), 0, "a week is not over yet");
    assert_eq!(pass(NOW + KEPT_DAYS * DAY + 1), 1);

    let half = vec![b'a'; usize::try_from(MOST / 2).expect("a length")];
    spool.lay("masked-a.hook", &half, -3650);
    pass(NOW - DAY);
    spool.lay("masked-b.hook", &half, 0);
    spool.lay("masked-c.hook", b"c", 0);
    assert_eq!(pass(NOW), 1);
    assert_eq!(spool.names(), ["masked-b.hook", "masked-c.hook"]);
}

/// The time of what a link leads to stays as it is.
#[cfg(unix)]
#[test]
fn a_link_keeps_the_time_of_what_it_leads_to() {
    let home = Home::new("aside-link-time").expect("a home of the test");
    let (file, link) = (home.folder().join("letter"), home.folder().join("link"));
    write_own(&file, b"a letter").expect("a file");
    std::os::unix::fs::symlink(&file, &link).expect("the link is made");
    let time = || {
        fs::metadata(&file)
            .and_then(|file| file.modified())
            .expect("a time")
    };
    let (before, day) = (time(), UNIX_EPOCH + Duration::from_secs(86_400));
    super::lies_since(&link, day);
    assert_eq!(time(), before);
    super::lies_since(&file, day);
    assert_eq!(time(), day);
}

/// Where the folder of the unread or that of the spool is a link, nothing of what it leads to is renamed,
/// written or removed, however old it is, and what is refused stays in the spool as it was kept. Once the
/// folder is one of the home, the next pass takes it up.
#[test]
fn nothing_is_done_behind_a_link() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let theirs = |folder: &Path| {
        let mut files: Vec<(PathBuf, Vec<u8>)> = fs::read_dir(folder)
            .expect("the folder lists")
            .map(|file| file.expect("a file").path())
            .map(|file| (file.clone(), fs::read(&file).expect("the file reads")))
            .collect();
        files.sort();
        files
    };
    let lay = |folder: &Path| {
        for name in [
            "masked-old.hook",
            "letter.txt",
            "notes.torn",
            "masked-later.txt",
        ] {
            write_own(&folder.join(name), VALUE.as_bytes()).expect("a file of a person");
        }
        // One that others may write is none that the drain searches.
        let shared = folder.join("shared.txt");
        fs::write(&shared, VALUE).expect("a file of a person");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&shared, fs::Permissions::from_mode(0o666)).expect("its rights");
        }
        let later = UNIX_EPOCH + Duration::from_secs(4_102_444_800);
        File::options()
            .write(true)
            .open(folder.join("masked-later.txt"))
            .and_then(|file| file.set_modified(later))
            .expect("the time of the file is set");
        later
    };
    let modified = |folder: &Path| {
        let metadata = fs::metadata(folder.join("masked-later.txt"));
        metadata
            .and_then(|metadata| metadata.modified())
            .expect("a time")
    };
    let pass = |spool: &Spool, stay: u64| {
        for now in [NOW, NOW + 400 * DAY] {
            let drained = by(&sanitizer, now, |asides| spool.pass(asides));
            let stays = Drained {
                stay,
                ..Drained::default()
            };
            assert_eq!(drained, stays);
        }
    };

    let elsewhere = Home::new("aside-elsewhere").expect("a folder of a person");
    let later = lay(elsewhere.folder());
    let before = theirs(elsewhere.folder());
    let spool = Spool::new("aside-link");
    let unread = spool.folder.join(UNREAD);
    link_to_folder(elsewhere.folder(), &unread);
    assert_eq!(
        links(spool.home.folder()).expect("it lists"),
        std::slice::from_ref(&unread)
    );
    spool.keep(1, VALUE);
    let file = spool.folder.join(format!("{}.hook", stamp(2).text()));
    write_own(&file, VALUE.as_bytes()).expect("a file of the earlier form");
    pass(&spool, 2);
    let segments = spool.segments();
    pass(&spool, 2);
    assert_eq!(
        spool.segments(),
        segments,
        "the segment is not written again"
    );
    assert_eq!(theirs(elsewhere.folder()), before);
    assert_eq!(modified(elsewhere.folder()), later);
    let old = elsewhere.folder().join("masked-old.hook");
    let refused = let_go(&old, &spool.folder).expect_err("it is not the drain's to remove");
    assert_eq!(refused.kind(), io::ErrorKind::NotADirectory);
    let harness = spool.folder.with_file_name("linked");
    link_to_folder(elsewhere.folder(), &harness);
    let refused = let_go(&old, &harness).expect_err("nor where the harness is a link");
    assert_eq!(refused.kind(), io::ErrorKind::NotADirectory);
    assert_eq!(
        links(spool.home.folder()).expect("it lists"),
        [unread.clone(), harness.clone()]
    );
    assert_eq!(
        waiting(spool.home.folder()).expect("the spool reads").len(),
        2
    );
    // Of a link the system removes the link: as a folder on Windows, and as a file elsewhere.
    let unlinked = fs::remove_dir(&unread).or_else(|_| fs::remove_file(&unread));
    unlinked.expect("the link goes");
    assert_eq!(links(spool.home.folder()).expect("it lists"), [harness]);
    assert_eq!(by(&sanitizer, NOW, |asides| spool.pass(asides)).unread, 2);
    assert_eq!(spool.names().len(), 2);

    let theirs_too = elsewhere.folder().join("shop");
    make_own_folder(&theirs_too).expect("a folder in it");
    lay(&theirs_too);
    let before = theirs(&theirs_too);
    let home = Home::new("aside-link-spool").expect("a home of the test");
    let linked = Spool {
        folder: home.folder().join(SPOOL).join("shop"),
        home,
    };
    let place = linked.home.folder().join(SPOOL);
    link_to_folder(elsewhere.folder(), &place);
    assert_eq!(links(linked.home.folder()).expect("it lists"), [place]);
    pass(&linked, 5);
    assert_eq!(theirs(&theirs_too), before);
}

/// What an earlier build set aside as it came is searched once, and what it kept of torn bytes goes.
/// What this build set aside stays as it is.
#[test]
fn what_an_earlier_build_set_aside_is_searched_once() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-earlier");
    spool.lay("one.hook", VALUE.as_bytes(), 1);
    spool.lay("one-1.hook", b"no value", 1);
    spool.lay("d1.seg.12.torn", &VALUE.as_bytes()[1..], 1);
    spool.lay("masked-one.hook", b"set aside before", 1);
    let count = spool.home.folder().join(SPOOL).join("claude-code.count");
    write_own(&count, b"3 120\n").expect("the count of an earlier build");
    let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
    assert_eq!((drained.unread, drained.gone.torn), (0, 1));
    let aside = spool.aside();
    assert!(aside.iter().all(|(name, _)| name.starts_with(MASKED)));
    // Which of two files that ask for one name has it hangs on the order in which they are listed.
    let mut texts: Vec<&[u8]> = aside.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    texts.sort_unstable();
    let mut expected = [HANDLE.as_bytes(), b"no value", b"set aside before"];
    expected.sort_unstable();
    assert_eq!(texts, expected);
    assert_eq!(
        by(&sanitizer, NOW, |asides| spool.pass(asides)),
        Drained::default()
    );
    assert_eq!(Gone::read(&spool.folder).torn, 1);
}

thread_local! {
    /// The name of a file that another program holds, so that this thread cannot remove it.
    static HELD: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Whether this thread cannot read what an earlier build set aside.
    static UNREADABLE: Cell<bool> = const { Cell::new(false) };
}

/// Refuses the read of a file of an earlier build where [`UNREADABLE`] says so.
pub(super) fn unreadable() -> io::Result<()> {
    if UNREADABLE.get() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

/// Refuses the removal of the file that [`HELD`] names, as the system does.
pub(super) fn held(file: &Path) -> io::Result<()> {
    let held = HELD.with_borrow(|held| held.as_ref().is_some_and(|name| file.ends_with(name)));
    if held {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(())
}

/// A file that another program holds open stays as it is and is told each time, however many passes come,
/// and no copy of it is left beside it. The files behind it are searched all the same, and what lies
/// there too long goes. The first pass after the other program let go of it takes it up.
#[test]
fn a_file_that_another_program_holds_is_left_with_no_copy_of_it() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    for name in ["a-held.hook", "a-held.seg.12.torn"] {
        let spool = Spool::new("aside-held");
        spool.lay(name, VALUE.as_bytes(), 1);
        spool.lay("b-free.hook", VALUE.as_bytes(), 1);
        spool.lay("masked-old.hook", b"old", KEPT_DAYS + 1);
        HELD.set(Some(name.to_owned()));
        for _ in 0..3 {
            let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
            let told = [(
                spool.folder.join(UNREAD).join(name),
                io::ErrorKind::PermissionDenied,
            )];
            // A torn one goes unsearched, so it is not one that was refused and kept.
            assert_eq!([&*drained.kept, &*drained.left].concat(), told);
            assert_eq!(spool.names(), [name, "masked-b-free.hook"]);
        }
        HELD.set(None);
        let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
        assert!(
            drained.kept.is_empty() && drained.left.is_empty(),
            "{drained:?}"
        );
        let aside = spool.aside();
        assert!(aside.iter().all(|(name, _)| name.starts_with(MASKED)));
        assert!(aside.iter().all(|(_, bytes)| !holds(bytes, VALUE)));
    }
}

/// A file of an earlier build that the system does not let the drain read now stays, and is told as left.
#[test]
fn a_file_of_an_earlier_build_that_does_not_read_now_is_left() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-unreadable");
    spool.lay("one.hook", VALUE.as_bytes(), 1);
    let unread = spool.folder.join(UNREAD).join("one.hook");
    UNREADABLE.set(true);
    let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
    UNREADABLE.set(false);
    assert_eq!(drained.left, [(unread, io::ErrorKind::PermissionDenied)]);
    assert_eq!(spool.names(), ["one.hook"]);
}

/// A segment that another program holds stays whole, with no copy of what is refused in it left beside
/// it, and no second segment with what is left of it.
#[test]
fn a_segment_that_another_program_holds_is_left_with_no_copy_of_it() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-held-segment");
    spool.keep(1, VALUE);
    spool.keep(2, "taken later");
    // The keeper is busy for each hook but `refused`, which ends the pass.
    let pass = |refused: Option<Stamp>, asides: &Asides<'_>| {
        let take = |hook: &Spooled, _: &[u8]| {
            let kind = if Some(hook.stamp) == refused {
                io::ErrorKind::InvalidData
            } else {
                io::ErrorKind::Other
            };
            (Taking::<()>::Now(Err(io::Error::from(kind))), ())
        };
        drain_batched(
            spool.home.folder(),
            4,
            asides,
            take,
            |(), ()| Ok(()),
            |_, _| {},
        )
        .expect_err("the pass ends early")
    };
    by(&sanitizer, NOW, |asides| pass(None, asides));
    let whole = spool.segments();
    assert_eq!(whole.len(), 1, "both hooks lie in one segment: {whole:?}");
    let name = whole[0].file_name().expect("a name").to_string_lossy();
    HELD.set(Some(name.into_owned()));
    for _ in 0..3 {
        by(&sanitizer, NOW, |asides| pass(Some(stamp(1)), asides));
        assert_eq!(spool.segments(), whole);
        assert!(spool.names().is_empty());
    }
    HELD.set(None);
    by(&sanitizer, NOW, |asides| pass(Some(stamp(1)), asides));
    assert_eq!(spool.names().len(), 1);
    let rest = spool.segments();
    assert!(rest.len() == 1 && rest != whole, "{rest:?}");
    let waits = waiting(spool.home.folder()).expect("the spool lists");
    assert_eq!(waits.len(), 1, "{waits:?}");
}

/// Where a hook of a segment cannot be set aside, those of it that were go again and the segment stays
/// whole, so that the passes make no copy after the other.
#[test]
fn a_segment_of_which_a_hook_cannot_be_set_aside_leaves_no_copy() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-unwritten");
    spool.keep(1, VALUE);
    spool.keep(2, VALUE);
    // The file that the second is written into beside its place cannot be made.
    let beside = format!("{MASKED}{}.hook.new", stamp(2).text());
    let beside = spool.folder.join(UNREAD).join(beside);
    make_own_folder(&spool.folder.join(UNREAD)).expect("the folder of the unread");
    make_own_folder(&beside).expect("a folder in the way");
    let pass = |asides: &Asides<'_>| {
        let refused = |_: &Spooled, _: &[u8]| {
            let why = io::Error::from(io::ErrorKind::InvalidData);
            (Taking::<()>::Now(Err(why)), ())
        };
        let home = spool.home.folder();
        drain_batched(home, 4, asides, refused, |(), ()| Ok(()), |_, _| {})
    };
    let set_aside = || {
        let files = fs::read_dir(spool.folder.join(UNREAD)).expect("it lists");
        files.count() - usize::from(beside.exists())
    };
    for _ in 0..3 {
        by(&sanitizer, NOW, pass).expect_err("the pass says why");
        assert_eq!((set_aside(), spool.segments().len()), (0, 1));
    }
    fs::remove_dir(&beside).expect("the way is free");
    let drained = by(&sanitizer, NOW, pass).expect("the pass drains");
    assert_eq!((drained.unread, set_aside()), (2, 2));
    assert_eq!(spool.segments().len(), 0);
}

/// A segment that a crash left with nothing in it goes with the next pass.
#[test]
fn a_segment_that_holds_nothing_goes() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-empty");
    write_own(&spool.folder.join("d0.seg"), b"").expect("a segment");
    assert_eq!(spool.segments().len(), 1);
    let drained = by(&sanitizer, NOW, |asides| spool.pass(asides));
    assert_eq!((drained.unread, spool.segments().len()), (0, 0));
}

/// A file that another program has open on Windows goes once it is closed, and the pass does not wait.
#[cfg(windows)]
#[test]
fn a_file_that_is_open_goes_once_it_is_closed() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let spool = Spool::new("aside-open");
    let old = "masked-old.hook";
    spool.lay(old, b"old", KEPT_DAYS + 1);
    // It shares every right, the removal among them, as an indexer does.
    let open = File::open(spool.folder.join(UNREAD).join(old)).expect("the file opens");
    let pass = || by(&sanitizer, NOW, |asides| spool.pass(asides)).gone.files;
    assert_eq!((pass(), spool.names()), (0, vec![old.to_owned()]));
    drop(open);
    assert_eq!((pass(), spool.names()), (1, Vec::new()));
}

/// Whoever asks learns what lies there and what went, by harness, and nothing of a folder that is none.
#[test]
fn what_lies_aside_and_what_went_is_told_by_harness() {
    let spool = Spool::new("aside-told");
    let home = spool.home.folder();
    let mut told = Aside {
        harness: "claude-code".to_owned(),
        folder: spool.folder.join(UNREAD),
        files: 0,
        bytes: 0,
        gone: Gone::default(),
    };
    assert_eq!(asides(home).expect("it lists"), [told.clone()]);
    spool.lay("masked-old", b"12345678", KEPT_DAYS + 1);
    spool.lay("masked-new", b"1234", 1);
    let (sanitizer, _, _) = guarding();
    sanitizer.ready();
    by(&sanitizer, NOW, |asides| spool.pass(asides));
    make_own_folder(&home.join(SPOOL).join("another")).expect("a folder of the spool");
    let other = Aside {
        harness: "another".to_owned(),
        folder: home.join(SPOOL).join("another").join(UNREAD),
        ..told.clone()
    };
    (told.files, told.bytes) = (1, 4);
    (told.gone.files, told.gone.bytes) = (1, 8);
    assert_eq!(asides(home).expect("it lists"), [other, told]);
    let none = Home::new("aside-none").expect("a home of the test");
    assert_eq!(asides(none.folder()).expect("nothing was kept"), []);
}
