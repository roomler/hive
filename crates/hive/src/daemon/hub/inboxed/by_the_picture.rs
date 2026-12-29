//! What a standing rule answers where its folders are read by the picture of the disk (`inbox.rs`), over folders on the disk
//! behind a gate that a test shuts.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use hive_core::id::RANDOM_BYTES;
use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_registry::file::{Disk as FilesOnDisk, Files, Item, Stamp, Standing};
use hive_store::ingest::places::{Disk, Resolution, Resolve};

use super::confirmed::confirms;
use super::folders::Case;
use super::served::get;
use super::*;
use crate::daemon::inbox::Looked;
use crate::daemon::inbox::place::OfAPlace;
use crate::daemon::listen::rules_answer;
use crate::daemon::picture::tests::{is_at_rest, over};
use crate::daemon::picture::{AGAIN, Person, Picture, Search, WITHIN};
use crate::daemon::waits::{BOUNDS, Waits};

/// Where the rule is stated.
const WORDS: &str = "the module doc of crates/hive/src/daemon/inbox.rs";

/// The disk of this node, of which the system gives up what lies below a folder that is shut.
#[derive(Default)]
struct Gate {
    shut: Mutex<Option<PathBuf>>,
}

impl Gate {
    fn is_shut(&self, path: &Path) -> bool {
        let shut = self.shut.lock().expect("no test panicked with it");
        // On Windows a path that the picture asks for begins with the sign of a canonical one.
        let is_below = |shut: &PathBuf| {
            let text = path.to_string_lossy();
            let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
            Path::new(plain).starts_with(shut)
        };
        shut.as_ref().is_some_and(is_below)
    }

    fn asks<T>(&self, path: &Path, ask: impl Fn(&Path) -> io::Result<T>) -> io::Result<T> {
        if self.is_shut(path) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        ask(path)
    }
}

impl Files for Gate {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asks(folder, |at| FilesOnDisk.items(at))
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asks(folder, |at| FilesOnDisk.entries(at))
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.asks(file, |at| FilesOnDisk.stamp(at))
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asks(file, |at| FilesOnDisk.read(at))
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.asks(path, |at| FilesOnDisk.canonical(at))
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.asks(path, |at| FilesOnDisk.standing(at))
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asks(file, |at| FilesOnDisk.read_here(at))
    }
}

impl Resolve for Gate {
    fn system(&self) -> System {
        Disk.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        if self.is_shut(Path::new(folder.as_str())) {
            return Resolution::default();
        }
        Disk.resolve(folder)
    }

    fn stands(&self, path: &str) -> Stands {
        if self.is_shut(Path::new(path)) {
            return Stands::Other;
        }
        Resolve::stands(&Disk, path)
    }
}

/// A case whose rules go by a picture of the disk behind a gate.
struct Seen {
    case: Case,
    gate: Arc<Gate>,
    picture: Picture,
}

impl Seen {
    /// One where the person confirmed the folder `shop`, and one beside it with the same project.
    fn new(name: &str) -> Self {
        Self::beside(name, |case| {
            (case.work).project("two", case.project, "name = \"shop\"\n");
        })
    }

    /// One where the person confirmed the folder `shop`, and what `makes` made beside it.
    fn beside(name: &str, makes: impl FnOnce(&Case)) -> Self {
        let mut case = Case::new(name);
        makes(&case);
        case.looks();
        confirms(&mut case.hubbed, 1);
        let gate = Arc::new(Gate::default());
        let person = Person {
            homes: vec![case.work.path("home")],
            ..Person::default()
        };
        let picture = over(
            (Arc::clone(&gate) as _, Arc::clone(&gate) as _),
            person,
            &case.clock,
        );
        picture.searches_by(Arc::new(OfAPlace));
        let (waits, lines) = Waits::open(&case.work.path("home"), BOUNDS);
        assert_eq!(lines, [""; 0]);
        case.hubbed.hub.go_by(&picture, waits);
        Self {
            case,
            gate,
            picture,
        }
    }

    /// The job of the tick alone, which `looked` before.
    fn falls_due(&mut self, looked: Looked) {
        if let Some(waiting) = self.case.hubbed.hub.fall_due_by(looked) {
            self.case.hubbed.hub.fell_due(waiting.kept_now());
        }
    }

    /// Has the folders read as the tick of the daemon does (`listen.rs`), and gives since when.
    fn looks(&mut self) -> Looked {
        let mut looked = Looked(None);
        for _ in 0..3 {
            let Some((picture, folders)) = self.case.hubbed.hub.looks_ahead(looked) else {
                break;
            };
            looked.0.get_or_insert_with(|| picture.now());
            picture.brings(&folders, WITHIN);
        }
        looked
    }

    /// The tick as the daemon does it: it looks first.
    fn ticks(&mut self) {
        let looked = self.looks();
        self.falls_due(looked);
    }

    /// The tick as the daemon has it, with its own look before it.
    fn ticks_by_itself(mut self) -> Self {
        let Hubbed { hub, token, page } = self.case.hubbed;
        let hub = Arc::new(Mutex::new(hub));
        let runtime = tokio::runtime::Builder::new_current_thread().build();
        let runtime = runtime.expect("a runtime");
        runtime.block_on(rules_answer(&hub));
        drop(runtime);
        let hub = Arc::into_inner(hub).expect("the tick is over");
        let hub = hub.into_inner().expect("no test panicked with it");
        self.case.hubbed = Hubbed { hub, token, page };
        self
    }

    /// Every folder answers again, also one of which the disk said that nothing is there, and the daemon ticks.
    fn is_back(&mut self) {
        self.passes_by(u64::try_from(AGAIN.as_millis()).expect("a time") + 1_000);
        for _ in 0..3 {
            self.picture.asks_again();
            is_at_rest(&self.picture);
            self.ticks();
        }
    }

    fn shuts(&self, folder: Option<&str>) {
        let mut shut = self.gate.shut.lock().expect("no test panicked with it");
        *shut = folder.map(|folder| self.case.work.path(folder));
    }

    /// Time goes on once every folder is read that somebody asked for. A reading that is out meanwhile took all that time, and
    /// its folder counts as silent then.
    fn passes_by(&self, millis: u64) {
        is_at_rest(&self.picture);
        self.case.clock.advance(ms(millis));
    }

    fn is_taken(&self, item: NeedsYouId) -> bool {
        matches!(stands(&self.case.hubbed, item), State::Taken(_))
    }

    /// The rule of which the inbox says that it will take `item`.
    fn named(&mut self, item: NeedsYouId) -> Option<String> {
        let (status, body) = get(&mut self.case.hubbed, &format!("/v1/inbox/{item}"));
        assert_eq!(status, 200, "{body}");
        let rule = body["item"]["rule_takes"]["rule"].as_str();
        rule.map(str::to_owned)
    }
}

/// The time after which a rule takes an item.
const WAIT: u64 = 45 * 60_000;

/// The job of the tick reads no folder. What was read as the item was raised is from before the tick, and no rule answers by it.
/// The tick has the folders read first.
#[test]
fn a_rule_answers_by_what_was_read_for_the_tick() {
    let mut seen = Seen::new("read-for-the-tick");
    let item = seen.case.asks("shop/src");
    is_at_rest(&seen.picture);
    assert_eq!(seen.named(item).as_deref(), Some("half-an-hour"), "{WORDS}");
    seen.passes_by(WAIT);
    let now = Looked(Some(seen.case.clock.now()));
    for looked in [Looked(None), now] {
        seen.falls_due(looked);
        assert!(!seen.is_taken(item), "it was read long ago: {WORDS}");
    }
    // Whoever only shows it goes by what was read last.
    assert_eq!(seen.named(item).as_deref(), Some("half-an-hour"), "{WORDS}");
    seen.passes_by(WAIT);
    seen.ticks();
    assert!(seen.is_taken(item), "{WORDS}");
}

/// The daemon has the folders read by itself, before its rules answer.
#[test]
fn the_tick_of_the_daemon_has_the_folders_read_for_its_rules() {
    let mut seen = Seen::new("by-the-tick");
    let item = seen.case.asks("shop/src");
    seen.passes_by(WAIT);
    let seen = seen.ticks_by_itself();
    assert!(seen.is_taken(item), "{WORDS}");
}

/// A rule answers in a worktree by the confirmed folder of its repository, which is not the folder of the session, so the tick asks
/// for it only once it knows that one. All was read a moment before the tick. Where the confirmed folder stands, the rule answers
/// in that one tick. Where it went since, or gives no answer, none does: what was read before the tick says nothing.
#[test]
fn the_tick_has_the_confirmed_folder_read_that_is_not_the_one_of_the_session() {
    for (became, is_taken) in [("stands", true), ("went", false), ("silent", false)] {
        let mut seen = Seen::beside("another-than-its-own", |case| {
            case.work.worktree_of("bare/.git", "confirmed");
            (case.work).project("confirmed", case.project, "name = \"shop\"\n");
        });
        seen.case.work.worktree_of("bare/.git", "later");
        (seen.case.work).project("later", seen.case.project, "name = \"shop\"\n");
        seen.case.looks();
        let item = seen.case.asks("later");
        let rule = (0..3).fold(None, |_, _| {
            is_at_rest(&seen.picture);
            seen.named(item)
        });
        assert!(rule.is_some(), "the premise: all of it is read");
        seen.passes_by(WAIT);
        assert!(seen.looks().0.is_some(), "the premise");
        seen.passes_by(5_000);
        match became {
            "went" => {
                let (from, to) = ("confirmed", seen.case.work.path("away"));
                std::fs::rename(seen.case.work.path(from), to).expect("the folder goes");
            }
            "silent" => seen.shuts(Some("confirmed")),
            _ => {}
        }
        let seen = seen.ticks_by_itself();
        assert_eq!(seen.is_taken(item), is_taken, "{became}: {WORDS}");
    }
}

/// Two worktrees of a repository hold the project that the person confirmed, and the list names the first one by its path for both.
/// The rules answer in a third one by that one alone. Where it is gone or gives no answer, none does by the second in its place, and
/// what becomes of the second is of no account.
#[test]
fn no_rule_answers_by_a_second_worktree_while_nobody_knows_the_confirmed_one() {
    let cases = [
        ("one", "stands", true),
        ("one", "went", false),
        ("one", "silent", false),
        ("two", "went", true),
        ("two", "silent", true),
    ];
    for (folder, became, is_taken) in cases {
        let mut seen = Seen::beside("a-second-worktree", |case| {
            for folder in ["one", "two"] {
                case.work.worktree_of("bare/.git", folder);
                (case.work).project(folder, case.project, "name = \"shop\"\n");
            }
        });
        seen.case.work.worktree_of("bare/.git", "later");
        (seen.case.work).project("later", seen.case.project, "name = \"shop\"\n");
        seen.case.looks();
        let (at, away) = (seen.case.work.path(folder), seen.case.work.path("away"));
        match became {
            "went" => std::fs::rename(&at, &away).expect("the folder goes"),
            "silent" => seen.shuts(Some(folder)),
            _ => {}
        }
        let item = seen.case.asks("later");
        seen.passes_by(WAIT);
        let mut seen = seen.ticks_by_itself();
        assert_eq!(seen.is_taken(item), is_taken, "{folder} {became}: {WORDS}");
        seen.shuts(None);
        if became == "went" {
            std::fs::rename(&away, &at).expect("the folder is back");
        }
        seen.is_back();
        assert!(seen.is_taken(item), "{folder} {became}: {WORDS}");
    }
}

/// The folder was read for the tick, and its drive went before the job of that tick. No rule answers there, as by the disk.
#[test]
fn no_rule_answers_in_a_folder_that_fell_silent_behind_the_look_of_its_tick() {
    for is_silent in [false, true] {
        let mut seen = Seen::new("silent-behind-the-look");
        let item = seen.case.asks("shop/src");
        seen.passes_by(WAIT);
        let looked = seen.looks();
        if is_silent {
            seen.shuts(Some("shop"));
            let path = seen.case.work.path("shop/src");
            let folder = Folder::new(path.to_str().expect("a text")).expect("a folder");
            (seen.picture).looks_for(&Search::of_a_place(folder), WITHIN);
        }
        seen.falls_due(looked);
        assert_eq!(seen.is_taken(item), !is_silent, "{is_silent}: {WORDS}");
    }
}

/// In a worktree that the list does not name a rule answers by the confirmed folder beside which it stands. While nobody knows
/// that one, none does, though all is known of the worktree, and the tick asks for it again.
#[test]
fn no_rule_answers_in_a_worktree_while_nobody_knows_the_confirmed_folder_beside_it() {
    for shut in [None, Some("beside")] {
        let mut seen = Seen::beside("nobody-knows-the-one-beside", |case| {
            case.work.worktree_of("bare/.git", "beside");
            (case.work).project("beside", case.project, "name = \"shop\"\n");
        });
        seen.case.work.worktree_of("bare/.git", "later");
        (seen.case.work).project("later", seen.case.project, "name = \"shop\"\n");
        seen.case.looks();
        seen.shuts(shut);
        let item = seen.case.asks("later");
        seen.passes_by(WAIT);
        seen.ticks();
        assert_eq!(seen.is_taken(item), shut.is_none(), "{shut:?}: {WORDS}");
        seen.shuts(None);
        seen.is_back();
        assert!(seen.is_taken(item), "{shut:?}: {WORDS}");
    }
}

/// A worktree that the list does not name stands with the confirmed folder of its repository, so the rules answer there by what is
/// known of both. While nobody knows the confirmed one, no rule answers.
#[test]
fn no_rule_answers_in_a_worktree_while_nobody_knows_the_folder_with_which_it_stands() {
    for (shut, is_taken) in [(None, true), (Some("confirmed"), false)] {
        let mut seen = Seen::beside("the-confirmed-one", |case| {
            case.work.worktree_of("bare/.git", "confirmed");
            (case.work).project("confirmed", case.project, "name = \"shop\"\n");
        });
        seen.case.work.worktree_of("bare/.git", "later");
        (seen.case.work).project("later", seen.case.project, "name = \"shop\"\n");
        seen.case.looks();
        seen.shuts(shut);
        let item = seen.case.asks("later");
        // Each look asks for the next folder by which a rule would answer.
        let rule = (0..3).fold(None, |_, _| {
            is_at_rest(&seen.picture);
            seen.named(item)
        });
        assert_eq!(rule.is_some(), is_taken, "{shut:?}: {WORDS}");
        seen.passes_by(WAIT);
        seen.ticks();
        assert_eq!(seen.is_taken(item), is_taken, "{shut:?}: {WORDS}");
        seen.shuts(None);
        seen.is_back();
        assert!(seen.is_taken(item), "{shut:?}: {WORDS}");
    }
}

/// A folder is taken away, or another one is put in its place, a moment after somebody read it, and a tick comes. By the disk no
/// rule answers there any more, and none does by what was read before that tick.
#[test]
fn no_rule_answers_by_what_was_read_before_its_tick() {
    for is_replaced in [false, true] {
        let mut seen = Seen::new("read-before-the-tick");
        let item = seen.case.asks("shop/src");
        seen.passes_by(WAIT);
        let before = seen.looks();
        assert!(before.0.is_some(), "the premise: it was read");
        let (folder, away) = ("shop/src", seen.case.work.path("away"));
        std::fs::rename(seen.case.work.path(folder), &away).expect("the folder goes");
        if is_replaced {
            // One that is a project of its own, of which nobody confirmed a rule.
            let other = ProjectId::new(Timestamp::MIN, [0x33; RANDOM_BYTES]);
            seen.case.work.project(folder, other, "name = \"other\"\n");
        }
        for _ in 0..3 {
            seen.passes_by(5_000);
            seen.ticks();
            assert!(!seen.is_taken(item), "replaced: {is_replaced}: {WORDS}");
        }
        if is_replaced {
            std::fs::remove_dir_all(seen.case.work.path(folder)).expect("it is taken away");
        }
        std::fs::rename(&away, seen.case.work.path(folder)).expect("the folder is back");
        seen.is_back();
        assert!(seen.is_taken(item), "replaced: {is_replaced}: {WORDS}");
    }
}

/// While nobody knows the folder in which it was asked, no rule answers, and the item is the person's, who may answer. The tick
/// asks again, and once the folder is known the rule answers there.
#[test]
fn no_rule_answers_where_nobody_knows_the_folder() {
    for shut in ["shop", "shop/src", "shop/.git", "shop/.hive"] {
        // Before the item was raised, and after its folder was read once.
        for was_read in [false, true] {
            let told = format!("{shut}, read before: {was_read}");
            let mut seen = Seen::new("nobody-knows-the-folder");
            if !was_read {
                seen.shuts(Some(shut));
            }
            let item = seen.case.asks("shop/src");
            is_at_rest(&seen.picture);
            seen.shuts(Some(shut));
            seen.passes_by(WAIT);
            for _ in 0..3 {
                seen.ticks();
                assert!(!seen.is_taken(item), "{told}: {WORDS}");
                assert!(
                    matches!(stands(&seen.case.hubbed, item), State::Open),
                    "{told}: {WORDS}"
                );
                seen.passes_by(5_000);
            }
            seen.shuts(None);
            seen.is_back();
            assert!(seen.is_taken(item), "{told}: {WORDS}");
        }
    }
}
