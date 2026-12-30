//! Work of a project waits for the file of a checkout by the own name of that one. A link of the person in the place of
//! another one leads there, and the drive behind it goes, or nobody says for a while whose the link is: whichever name
//! the registry has for the two, no work that waited goes on by an answer that nobody gave.

use hive_api::contract::project_moves::{MoveFile, SaidOfMove};

use super::a_link_of_a_repository::Followed;
use super::alike::sides;
use super::gone_with_its_folder::{Goes, Shop};
use super::*;

/// Three checkouts of one project: `shop`, in whose place a link comes, `till`, to which that leads, and a third one,
/// whose file places all work that waits for no other.
struct Tills {
    world: World,
    watching: Option<Watching>,
    disk: Arc<Followed>,
    shop: PathBuf,
    till: PathBuf,
    began: Timestamp,
}

/// Why nobody says where the link leads or what is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Silence {
    /// Nobody may know whether a folder is one of a repository.
    Marks,
    /// The drive of `till` is away.
    Drive,
    /// That of the shop is, with the link.
    OfTheLink,
}

impl Tills {
    /// The registry has the shop before `till`, or after it.
    fn new(name: &str, is_first: bool) -> Self {
        Self::with(name, is_first, (SHOP, "shop"))
    }

    /// The same, where `till` is a checkout of this project.
    fn with(name: &str, is_first: bool, of_till: (u8, &str)) -> Self {
        let world = World::new(name);
        let of_the_shop = |one: &str| world.declare(one, (SHOP, "shop"), None);
        let [shop, third] = ["near/shop", "third"].map(of_the_shop);
        let till = world.declare("far/till", of_till, None);
        let disk = Arc::new(Followed::default());
        let mut tills = Self {
            began: world.clock.now(),
            world,
            watching: None,
            disk,
            shop,
            till,
        };
        tills.starts();
        let mut order = [&tills.shop, &tills.till, &third];
        if !is_first {
            order.swap(0, 1);
        }
        for one in order {
            let _ = tills.watching().checkouts(None).below(&text(one));
        }
        tills.passes(1);
        tills.began = tills.world.clock.now();
        tills.scan();
        tills
    }

    fn watching(&self) -> &Watching {
        self.watching.as_ref().expect("a daemon runs")
    }

    fn starts(&mut self) {
        self.watching = None;
        let (files, places) = (Arc::clone(&self.disk), Arc::clone(&self.disk));
        let reader = Box::new(self.world.store.reader());
        let started = self.world.start_within(files, places, reader, ANSWERED);
        self.watching = Some(started.0);
    }

    fn scan(&mut self) -> Option<String> {
        let watching = self.watching.as_mut().expect("a daemon runs");
        self.world.scan(watching)
    }

    fn passes(&self, millis: u64) {
        let span = Span::from_millis(millis).expect("a time");
        self.world.clock.advance(span);
    }

    /// A minute later a scan asks for what gave no answer, and each gives one. No scan follows.
    fn asks_again(&mut self) {
        self.passes(61_000);
        let watching = self.watching.as_mut().expect("a daemon runs");
        let (_, looks) = watching.scan_and_ask();
        assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    }

    /// The shop is deleted, which a scan sees or not, and a link of the person to `till` comes in its place.
    fn links(&mut self, is_seen: bool) {
        std::fs::remove_dir_all(&self.shop).expect("the folder goes");
        if is_seen {
            self.scan();
        }
        link_to_folder(&self.till, &self.shop);
    }

    fn loses_its_file(&self) {
        std::fs::remove_file(project_file(&self.till)).expect("the file goes");
    }

    fn is_silent(&self, by: Silence, is_so: bool) {
        let drive = match by {
            Silence::Marks => return self.disk.refuses.store(is_so, Ordering::SeqCst),
            Silence::Drive => "far",
            Silence::OfTheLink => "near",
        };
        let drive = self.world.home.folder().join(drive);
        let mut goes = [drive.clone(), drive.with_extension("away")];
        if !is_so {
            goes.reverse();
        }
        std::fs::rename(&goes[0], &goes[1]).expect("the drive goes or comes");
    }

    /// What shadow mode is given in the folder `at`, which asks for no checkout.
    fn given(&self, project: ProjectId, at: &Path) -> OfRoutes {
        let policies = self.watching().checkouts(None).policies();
        policies.policy(&session(project, self.began), Some(&text(at)))
    }

    /// Whether work of the project waits in the old place and in `till`. A session that is filed under no project waits for
    /// the shop in its place at any time.
    fn wait(&self, of: &str) -> [bool; 2] {
        let first = self.given(ids().unfiled, &self.shop);
        assert_eq!(first, unknown(&self.shop), "{of}: {RULE}");
        [&self.shop, &self.till].map(|at| matches!(self.given(id(SHOP), at), OfRoutes::Waits(_)))
    }

    /// Work of the project waits for the file of `till`, in the old place and there, and says so.
    fn assert_waits(&self, of: &str) {
        assert_eq!(self.wait(of), [true; 2], "{of}: {RULE}");
        for at in [&self.shop, &self.till] {
            let given = self.given(id(SHOP), at);
            assert_eq!(given, unknown(&self.till), "{of}, {}: {RULE}", at.display());
        }
    }
}

/// Work waits in a checkout that lost its project file. Then a link of the person leads there from the place of one that
/// is gone. The registry has the two for one, by the name that came first, so perhaps by that of the one that is gone. The
/// work waits on for the same file, there and in the old place, for shadow mode, a worker and a launch, over a start as
/// well, and goes on once the file is back.
#[test]
fn a_link_to_a_checkout_without_its_file_ends_no_wait_for_that() {
    for is_first in [true, false] {
        for is_seen in [true, false] {
            let of = format!("the shop first: {is_first}, seen to go: {is_seen}");
            let mut tills = Tills::new("kept-own-name", is_first);
            // A session may name the folder by a link of the person that is no checkout.
            let by = tills.world.home.folder().join("by");
            link_to_folder(&tills.till, &by);
            tills.loses_its_file();
            tills.scan();
            let there = tills.given(id(SHOP), &tills.till);
            assert_eq!(there, unknown(&tills.till), "{of}, the premise: {RULE}");
            tills.links(is_seen);
            for start in [false, true] {
                if start {
                    tills.starts();
                }
                for scan in 0..3 {
                    tills.scan();
                    tills.assert_waits(&format!("{of}, a start: {start}, scan {scan}"));
                }
                let filed = session(id(SHOP), tills.began);
                for at in [&tills.shop, &tills.till] {
                    let given = sides(tills.watching(), &filed, &place(at));
                    assert_eq!(
                        given,
                        [(); 3].map(|()| unknown(&tills.till)),
                        "{of}: {RULE}"
                    );
                }
                let [_, worker, _] = sides(tills.watching(), &filed, &place(&by));
                assert_eq!(worker, unknown(&tills.till), "{of}, by a link: {RULE}");
                // The checkout stands, so no words say that it is gone.
                let grounds = tills.watching().grounds(None);
                let stands = grounds.stands(Some(&place(&tills.till)));
                let (_, says) = stands.ways_and_way_out(id(SHOP), Some(tills.began));
                let is_gone = says.is_some_and(|says| says.contains("is gone with"));
                assert!(!is_gone, "{of}, a start: {start}: {RULE}");
            }
            tills.world.declare("far/till", (SHOP, "shop"), None);
            tills.scan();
            assert_eq!(tills.wait(&of), [false; 2], "{of}: {RULE}");
        }
    }
}

/// Work waits for the file of the checkout behind the link, or the file goes in the silence. The drive of that goes, or
/// nobody says whose the link is, while the daemon runs or over a start: the work waits, from the first moment to the last,
/// also between the answer and the scan after it, and goes on once the file is back.
#[test]
fn no_work_behind_a_link_goes_on_by_an_answer_that_nobody_gave() {
    for is_first in [true, false] {
        for (by, goes_in_it) in [
            (Silence::Marks, false),
            (Silence::Marks, true),
            (Silence::Drive, false),
            (Silence::OfTheLink, false),
            (Silence::OfTheLink, true),
        ] {
            for starts in [false, true] {
                let of = format!(
                    "the shop first: {is_first}, {by:?}, a start: {starts}, the file goes in it: {goes_in_it}"
                );
                let mut tills = Tills::new("kept-own-silent", is_first);
                if !goes_in_it {
                    tills.loses_its_file();
                }
                tills.links(true);
                for _ in 0..2 {
                    tills.scan();
                }
                assert_eq!(tills.wait(&of), [!goes_in_it; 2], "{of}, the premise");
                tills.is_silent(by, true);
                if starts {
                    tills.starts();
                }
                if goes_in_it {
                    tills.scan();
                    tills.loses_its_file();
                    tills.scan();
                }
                assert_eq!(tills.wait(&of), [true; 2], "{of}, at once: {RULE}");
                for _ in 0..2 {
                    tills.scan();
                    assert_eq!(tills.wait(&of), [true; 2], "{of}, a scan later: {RULE}");
                }
                tills.asks_again();
                assert_eq!(tills.wait(&of), [true; 2], "{of}, a minute later: {RULE}");
                tills.is_silent(by, false);
                tills.asks_again();
                assert_eq!(tills.wait(&of), [true; 2], "{of}, it answers: {RULE}");
                for _ in 0..2 {
                    tills.scan();
                    tills.assert_waits(&format!("{of}, after the answer"));
                }
                tills.world.declare("far/till", (SHOP, "shop"), None);
                tills.scan();
                assert_eq!(
                    tills.wait(&of),
                    [false; 2],
                    "{of}, the file is back: {RULE}"
                );
            }
        }
    }
}

/// The link leads to a checkout of another project, which declared that one itself. It is held to its own, whichever name
/// the registry has for the two: work there waits for no word of the person, and nothing changes while nobody says whose the
/// link is. So it is too once no file declares the project of the shop any more, and the person is asked of that alone.
#[test]
fn a_checkout_behind_a_link_is_held_to_the_project_that_it_declared_itself() {
    for is_first in [true, false] {
        let of = format!("the shop first: {is_first}");
        let mut tills = Tills::with("kept-own-other", is_first, (CLIENTS, "clients"));
        tills.links(true);
        for is_silent in [false, true, false] {
            tills.is_silent(Silence::Marks, is_silent);
            for _ in 0..2 {
                tills.scan();
                for (project, at) in [
                    (CLIENTS, &tills.till),
                    (CLIENTS, &tills.shop),
                    (SHOP, &tills.shop),
                ] {
                    let given = tills.given(id(project), at);
                    let waits = matches!(given, OfRoutes::Waits(_));
                    assert!(!waits, "{of}, silent: {is_silent}: {given:?}: {RULE}");
                }
                let page = tills.watching().moves.page(tills.world.clock.now());
                assert_eq!(page.items, [], "{of}, silent: {is_silent}: {RULE}");
            }
        }
        let third = tills.world.home.folder().join("third");
        std::fs::remove_dir_all(third).expect("the third goes");
        tills.scan();
        for (project, at, must) in [
            (CLIENTS, &tills.till, false),
            (CLIENTS, &tills.shop, false),
            (SHOP, &tills.shop, true),
        ] {
            let given = tills.given(id(project), at);
            let waits = matches!(given, OfRoutes::Waits(_));
            assert_eq!(waits, must, "{of}, no file is left: {given:?}: {RULE}");
        }
        let page = tills.watching().moves.page(tills.world.clock.now());
        let asked: Vec<_> = page.items.iter().map(|one| one.project).collect();
        assert_eq!(asked, [id(SHOP)], "{of}: {RULE}");
        let mut files = page.items[0].files.iter();
        let other = files.find(|file| file.project == Some(id(CLIENTS)));
        assert_eq!(other, None, "{of}: {RULE}");
    }
}

/// A checkout moves to another drive and leaves a link, and the drive goes while the daemon runs. Work in the old place goes
/// by no file of another checkout then. Where Hive knew the new place, it waits for that until the drive is back, and
/// otherwise it goes on by the files as they loaded last.
#[test]
fn work_in_the_old_place_goes_by_no_other_checkout_while_the_drive_of_the_new_one_is_away() {
    for is_known in [true, false] {
        let mut shop = Shop::new("kept-own-drive");
        let other = "[default]\ntier = \"fast\"\n";
        shop.world.write("clone/.hive/router.toml", other);
        let drive = shop.world.home.folder().join("far");
        std::fs::create_dir(&drive).expect("a drive");
        let left = drive.join("left");
        std::fs::rename(&shop.shop, &left).expect("the checkout moves");
        link_to_folder(&left, &shop.shop);
        let left = FilesOnDisk.canonical(&left).expect("the new place");
        if is_known {
            let _ = shop.watching().checkouts(None).below(&text(&left));
        }
        shop.scan();
        let filed = session(id(SHOP), shop.began);
        let given = |shop: &Shop, at: &Path| {
            let watching = shop.watching.as_ref().expect("a daemon runs");
            let policies = watching.checkouts(None).policies();
            policies.policy(&filed, Some(&text(at)))
        };
        let before = given(&shop, &shop.shop);
        assert_ne!(before, given(&shop, &shop.clone), "the premise: {RULE}");
        assert!(matches!(before, OfRoutes::By(_)), "the premise: {RULE}");
        let away = drive.with_extension("away");
        std::fs::rename(&drive, &away).expect("the drive goes");
        let silent = if is_known {
            unknown(&left)
        } else {
            before.clone()
        };
        for _ in 0..2 {
            shop.scan();
            assert_eq!(given(&shop, &shop.shop), silent, "{is_known}: {RULE}");
        }
        std::fs::rename(&away, &drive).expect("the drive comes back");
        shop.scan();
        assert_eq!(given(&shop, &shop.shop), before, "{is_known}: {RULE}");
    }
}

/// Two folders took the place of each other, and the notes are of different times: each leads to the other one. Nobody knows
/// then which files hold the work, so it waits.
#[test]
fn work_waits_where_two_notes_lead_to_each_other() {
    for is_first in [true, false] {
        let of = format!("the shop first: {is_first}");
        let mut tills = Tills::new("kept-own-ring", is_first);
        tills.loses_its_file();
        tills.links(true);
        tills.scan();
        let (shop, till) = (tills.shop.clone(), tills.till.clone());
        {
            let shared = &tills.watching().moves.held;
            let mut held = shared.lock().expect("what the scans share");
            let led = &mut Arc::make_mut(&mut held.places).led;
            assert_eq!(led.get(&shop), Some(&till), "{of}, the premise: {RULE}");
            led.insert(till, shop);
        }
        assert_eq!(tills.wait(&of), [true; 2], "{of}: {RULE}");
    }
}

/// The folder of the shop comes back in the place of the link, with a project file that does not load. Whoever asks while
/// the scan reads it is told what is told before and after: the work there waits.
#[test]
fn work_waits_while_a_scan_reads_the_folder_that_comes_back_in_the_place_of_a_link() {
    for is_first in [true, false] {
        for is_seen in [true, false] {
            let of = format!("the shop first: {is_first}, seen to go: {is_seen}");
            let mut tills = Tills::new("kept-own-back", is_first);
            tills.loses_its_file();
            tills.links(is_seen);
            tills.scan();
            tills.assert_waits(&of);
            unlink(&tills.shop);
            tills.world.write("near/shop/.hive/project.toml", "id = ");
            let heard = Arc::new(Mutex::new(Vec::new()));
            let checkouts = tills.watching().checkouts(None);
            let (filed, at) = (session(id(SHOP), tills.began), text(&tills.shop));
            let told = Arc::clone(&heard);
            tills.disk.at_each(Some(Box::new(move || {
                let given = checkouts.policies().policy(&filed, Some(&at));
                let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
                told.push(matches!(given, OfRoutes::Waits(_)));
            })));
            tills.scan();
            tills.disk.at_each(None);
            let heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(heard.len() > 3, "{of}: the scan asks");
            let gone_on = heard.iter().position(|waits| !waits);
            assert_eq!(gone_on, None, "{of}, of {}: {RULE}", heard.len());
            let given = tills.given(id(SHOP), &tills.shop);
            assert_eq!(given, unknown(&tills.shop), "{of}: {RULE}");
        }
    }
}

/// A checkout moves and leaves a link, and loses its project file in the new place. Work there waits for that where a
/// session had started there, and the word of the person that the project is gone ends the wait in both places, over a
/// start as well. Where none had, nobody knows the new place for a checkout, and the one that moved is gone.
#[test]
fn work_in_the_new_place_of_a_checkout_waits_for_its_file_until_the_word_of_the_person() {
    // Whether a session started in the new place, and whether a scan saw the link before that.
    for (is_known, is_seen) in [(true, false), (true, true), (false, true)] {
        let mut shop = Shop::new("kept-own-moved");
        std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
        shop.goes(Goes::Linked);
        let left = FilesOnDisk.canonical(&shop.world.home.folder().join("left"));
        let left = left.expect("the new place");
        if is_seen {
            shop.scan();
        }
        if is_known {
            let _ = shop.watching().checkouts(None).below(&text(&left));
        }
        shop.scan();
        let third = shop.world.declare("third", (SHOP, "shop"), None);
        let _ = shop.watching().checkouts(None).below(&text(&third));
        std::fs::remove_file(project_file(&left)).expect("the file goes");
        let filed = session(id(SHOP), shop.began);
        let given = |shop: &Shop| {
            let watching = shop.watching.as_ref().expect("a daemon runs");
            let policies = watching.checkouts(None).policies();
            [&shop.shop, &left].map(|at| policies.policy(&filed, Some(&text(at))))
        };
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            for _ in 0..2 {
                shop.scan();
                let given = given(&shop);
                if is_known {
                    let waits = [(); 2].map(|()| unknown(&left));
                    assert_eq!(given, waits, "seen: {is_seen}, {start}: {RULE}");
                } else {
                    let waits = given.map(|one| matches!(one, OfRoutes::Waits(_)));
                    assert_eq!(waits, [false; 2], "{start}: {RULE}");
                }
            }
        }
        if !is_known {
            continue;
        }
        // No file declares the project any more, so the person can say that it is gone.
        std::fs::remove_dir_all(&third).expect("the third goes");
        shop.scan();
        shop.says(SaidOfMove::Gone);
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            for _ in 0..2 {
                shop.scan();
                let waits = given(&shop).map(|one| matches!(one, OfRoutes::Waits(_)));
                assert_eq!(
                    waits, [false; 2],
                    "after the word, seen: {is_seen}, {start}: {RULE}"
                );
            }
        }
    }
}

/// The shop moves and leaves a link, and a session starts in the new place, so Hive knows the checkout by both names. The
/// registry has it by the old one where `is_first`, and by the new one after a start.
fn moved(name: &str, is_first: bool) -> (Shop, PathBuf) {
    let mut shop = Shop::new(name);
    shop.goes(Goes::Linked);
    let left = shop.world.home.folder().join("left");
    let left = FilesOnDisk.canonical(&left).expect("the new place");
    is_met_behind_the_link(&mut shop, &left, is_first);
    (shop, left)
}

/// A session starts in `other`, to which the link in the place of the shop leads.
fn is_met_behind_the_link(shop: &mut Shop, other: &Path, is_first: bool) {
    shop.scan();
    let _ = shop.watching().checkouts(None).below(&text(other));
    shop.scan();
    if !is_first {
        shop.starts_again();
        shop.scan();
    }
    let snapshot = shop.watching().current();
    let has = |one: &Path| (snapshot.roots()).contains(&Root::Repository(one.to_owned()));
    let has = [shop.shop.as_path(), other].map(has);
    assert_eq!(has, [is_first, !is_first], "the premise: {RULE}");
}

/// Whether work of `project` waits in `at`, for shadow mode, which asks for no checkout.
fn waits_in(shop: &Shop, project: u8, at: &Path) -> bool {
    let watching = shop.watching.as_ref().expect("a daemon runs");
    let policies = watching.checkouts(None).policies();
    let given = policies.policy(&session(id(project), shop.began), Some(&text(at)));
    matches!(given, OfRoutes::Waits(_))
}

/// A project file as the person is shown it: where it stands, and which project it names where it loads.
type Shown = (String, Option<ProjectId>);

/// Which projects wait for the word of the person, each with the project files that they are shown.
fn asked_of_the_person(watching: &Watching) -> Vec<(ProjectId, Vec<Shown>)> {
    let now = watching.clock.now();
    let items = watching.moves.page(now).items.into_iter();
    let files = |files: Vec<MoveFile>| files.into_iter().map(|one| (one.file, one.project));
    (items.map(|one| (one.project, files(one.files).collect()))).collect()
}

/// The checkout behind the link names another project than the shop, which the clone keeps in its place: it moved there and
/// got a new id, or the link leads to a checkout that Hive never read.
fn of_another_project(name: &str, has_moved: bool, is_first: bool) -> (Shop, PathBuf) {
    if has_moved {
        let (mut shop, left) = moved(name, is_first);
        shop.world.declare("left", (CLIENTS, "clients"), None);
        shop.scan();
        return (shop, left);
    }
    let mut shop = Shop::new(name);
    shop.goes(Goes::Deleted);
    let other = shop.world.declare("other", (CLIENTS, "clients"), None);
    link_to_folder(&other, &shop.shop);
    is_met_behind_the_link(&mut shop, &other, is_first);
    (shop, other)
}

const EACH_ORDER: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];

/// Work in a checkout behind a link that names another project now waits for the word of the person. They are asked once,
/// whichever name the registry has, and their word that it moved ends the wait in both places, over a start as well.
#[test]
fn the_word_on_a_checkout_behind_a_link_is_asked_for_once() {
    for (has_moved, is_first) in EACH_ORDER {
        let of = format!("it moved: {has_moved}, by the old name: {is_first}");
        let (mut shop, left) = of_another_project("kept-own-word", has_moved, is_first);
        for at in [&shop.shop, &left] {
            let waits = waits_in(&shop, CLIENTS, at);
            assert!(waits, "{of}, {}: {RULE}", at.display());
        }
        shop.says(SaidOfMove::Moved);
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            for scan in 0..3 {
                let of = format!("{of}, a start: {start}, scan {scan}");
                assert_eq!(asked_of_the_person(shop.watching()), [], "{of}: {RULE}");
                for (project, at) in [
                    (CLIENTS, &shop.shop),
                    (CLIENTS, &left),
                    (SHOP, &shop.shop),
                    (SHOP, &left),
                ] {
                    let waits = waits_in(&shop, project, at);
                    assert!(!waits, "{of}, {project} in {}: {RULE}", at.display());
                }
                shop.scan();
            }
        }
    }
}

/// The person is shown the project file of such a checkout once, by the name that the registry has, and no other one as if
/// it did not load.
#[test]
fn the_file_of_a_checkout_behind_a_link_is_shown_once() {
    for (has_moved, is_first) in EACH_ORDER {
        let (mut shop, left) = of_another_project("kept-own-once", has_moved, is_first);
        let by = if is_first { &shop.shop } else { &left };
        let files = [(&shop.clone, SHOP), (by, CLIENTS)];
        let files = files.map(|(at, project)| (file_of(at), Some(id(project))));
        let shown = asked_of_the_person(shop.watching());
        let of = format!("it moved: {has_moved}, by the old name: {is_first}");
        assert_eq!(shown, [(id(SHOP), files.to_vec())], "{of}: {RULE}");
    }
}

/// The person says that the project of the shop is gone, whose checkout moved, left a link and names another project now. It
/// is a checkout of that one by their word, so work there waits where it loses its project file, over a start as well.
#[test]
fn a_checkout_behind_a_link_that_took_another_project_is_kept_with_the_word_that_the_first_is_gone()
{
    for is_first in [true, false] {
        for starts in [true, false] {
            let of = format!("by the old name: {is_first}, a start after the word: {starts}");
            let (mut shop, left) = moved("kept-own-gone", is_first);
            std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
            let zoo = shop.world.declare("zoo", (CLIENTS, "clients"), None);
            let _ = shop.watching().checkouts(None).below(&text(&zoo));
            shop.world.declare("left", (CLIENTS, "clients"), None);
            shop.scan();
            shop.says(SaidOfMove::Gone);
            // The home keeps it with the word, for a daemon that ends right then.
            let Found::Kept(kept) = read(&shop.world.hive()) else {
                panic!("the file reads: {RULE}");
            };
            let held = kept.places.declared.get(&left).copied();
            assert_eq!(held, Some(id(CLIENTS)), "{of}: {RULE}");
            if starts {
                shop.starts_again();
            }
            shop.scan();
            assert!(!waits_in(&shop, CLIENTS, &left), "{of}: {RULE}");
            // The old name is let go with the first project where it was no root, and what began there with it.
            let kept = [&left, &shop.shop].map(|one| shop.world.kept().contains(one));
            assert_eq!(kept, [true, is_first], "{of}: {RULE}");
            std::fs::remove_file(project_file(&left)).expect("the file goes");
            for start in [false, true] {
                if start {
                    shop.starts_again();
                }
                for _ in 0..2 {
                    shop.scan();
                    let waits = waits_in(&shop, CLIENTS, &left);
                    assert!(waits, "{of}, lost, a start: {start}: {RULE}");
                }
            }
        }
    }
}

/// The checkout behind the link lost its project file, and the person said that its project is gone. Later a file comes that
/// names another project. It is a checkout again, by each of its names, so work there waits once that file is lost.
#[test]
fn a_checkout_behind_a_link_that_was_let_go_is_one_again_with_its_next_file() {
    for is_first in [true, false] {
        let (mut shop, left) = moved("kept-own-again", is_first);
        std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
        let zoo = shop.world.declare("zoo", (CLIENTS, "clients"), None);
        let _ = shop.watching().checkouts(None).below(&text(&zoo));
        std::fs::remove_file(project_file(&left)).expect("the file goes");
        shop.scan();
        shop.says(SaidOfMove::Gone);
        shop.scan();
        let of = format!("by the old name: {is_first}");
        assert!(!waits_in(&shop, CLIENTS, &left), "{of}, let go: {RULE}");
        shop.world.declare("left", (CLIENTS, "clients"), None);
        shop.scan();
        assert!(!waits_in(&shop, CLIENTS, &left), "{of}, a file: {RULE}");
        std::fs::remove_file(project_file(&left)).expect("the file goes");
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            for _ in 0..2 {
                shop.scan();
                let waits = waits_in(&shop, CLIENTS, &left);
                assert!(waits, "{of}, lost, a start: {start}: {RULE}");
            }
        }
    }
}

/// The checkout behind the link has a file that never loaded. The project that it declared last is known by either of its
/// names, so work of that project in another checkout learns that its limits are not known.
#[test]
fn a_checkout_behind_a_link_whose_file_never_loaded_is_held_to_what_it_declared_last() {
    for is_first in [true, false] {
        let (mut shop, left) = moved("kept-own-broken", is_first);
        let of = format!("by the old name: {is_first}");
        let clone = shop.clone.clone();
        assert!(
            unread_for(shop.watching(), &clone).is_empty(),
            "{of}: {RULE}"
        );
        std::fs::write(project_file(&left), "id = \n").expect("the file breaks");
        shop.starts_again();
        for _ in 0..2 {
            let unread = unread_for(shop.watching(), &clone);
            assert_eq!(unread.len(), 1, "{of}: {unread:?}: {RULE}");
            shop.scan();
        }
    }
}

/// A link comes in the place of one checkout and leads to another one, whose file never loaded. The files are those of the other
/// one, so it is held to what that one declared last, by whichever name the registry has it.
#[test]
fn a_file_behind_a_link_that_never_loaded_is_of_the_project_of_its_own_checkout() {
    for (project, is_named) in [((SHOP, "shop"), true), ((CLIENTS, "clients"), false)] {
        for is_first in [true, false] {
            let mut tills = Tills::with("kept-own-behind", is_first, project);
            let third = tills.world.home.folder().join("third");
            let third = FilesOnDisk.canonical(&third).expect("the third checkout");
            std::fs::write(project_file(&tills.till), "id = \n").expect("the file breaks");
            // A start reads the checkouts side by side. The one whose drive is away then comes last.
            let last = if is_first {
                Silence::Drive
            } else {
                Silence::OfTheLink
            };
            tills.is_silent(last, true);
            tills.starts();
            tills.is_silent(last, false);
            tills.asks_again();
            tills.scan();
            tills.links(true);
            tills.scan();
            for _ in 0..2 {
                let unread = unread_for(tills.watching(), &third);
                let of = format!("{project:?}, {is_first}");
                assert_eq!(
                    unread.len(),
                    usize::from(is_named),
                    "{of}: {unread:?}: {RULE}"
                );
                let of_the_shop = Root::Repository(tills.shop.clone());
                let current = tills.watching().current();
                let is_by_the_link = current.roots().contains(&of_the_shop);
                assert_eq!(is_by_the_link, is_first, "{of}, the premise");
                tills.scan();
            }
        }
    }
}

/// The last checkout of a project lost its file, and the person said that the project is gone. The project comes back
/// with another checkout, and a file that does not load with the first one. That one holds nothing. It would, had nobody
/// said so.
#[test]
fn a_checkout_whose_project_was_let_go_holds_nothing_by_a_file_that_never_loaded() {
    for is_said in [false, true] {
        let mut shop = Shop::new("kept-let-go-broken");
        std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
        std::fs::remove_file(project_file(&shop.shop)).expect("the file goes");
        shop.scan();
        if is_said {
            shop.says(SaidOfMove::Gone);
        }
        let other = shop.world.declare("other", (SHOP, "shop"), None);
        let _ = shop.watching().checkouts(None).below(&text(&other));
        shop.scan();
        let file = shop.world.write("shop/.hive/project.toml", "id = \n");
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            shop.scan();
            let unread = unread_for(shop.watching(), &other);
            let named = unread
                .iter()
                .any(|one| one.ends_with("shop/.hive/project.toml"));
            assert_eq!(
                named, !is_said,
                "{is_said}, {start}: {file:?}, {unread:?}: {RULE}"
            );
        }
    }
}

/// The project of a checkout has no place, since no file declares its parent. The checkout moves, leaves a link and takes
/// another project, of which nobody is asked. Nor is anybody once other files give the first project its place.
#[test]
fn a_checkout_behind_a_link_that_took_another_project_unasked_is_asked_for_no_word_later() {
    let (mine, office) = (3, 4);
    for is_first in [true, false] {
        let mut shop = Shop::new("kept-own-unasked");
        let at = shop.world.declare("mine", (mine, "mine"), Some("office"));
        let _ = shop.watching().checkouts(None).below(&text(&at));
        shop.scan();
        let left = shop.world.home.folder().join("left");
        std::fs::rename(&at, &left).expect("the checkout moves");
        link_to_folder(&left, &at);
        let left = FilesOnDisk.canonical(&left).expect("the new place");
        shop.shop = at;
        is_met_behind_the_link(&mut shop, &left, is_first);
        shop.world.declare("left", (CLIENTS, "clients"), None);
        shop.scan();
        let of = format!("by the old name: {is_first}");
        assert_eq!(asked_of_the_person(shop.watching()), [], "{of}: {RULE}");
        for (one, project, parent) in [
            ("office", (office, "office"), None),
            ("other", (mine, "mine"), Some("office")),
        ] {
            let one = shop.world.declare(one, project, parent);
            let _ = shop.watching().checkouts(None).below(&text(&one));
        }
        for _ in 0..2 {
            shop.scan();
            assert_eq!(
                asked_of_the_person(shop.watching()),
                [],
                "{of}, later: {RULE}"
            );
            for at in [&shop.shop, &left] {
                let waits = waits_in(&shop, CLIENTS, at);
                assert!(!waits, "{of}, {}: {RULE}", at.display());
            }
        }
    }
}

/// The link in the place of the shop leads to a checkout of another project, which declared that one itself. A clone of
/// either takes a new project, and the person says so. Their word is for no other checkout: the shop comes back in its place
/// with the project that it had, and nobody is asked.
#[test]
fn the_word_on_one_checkout_is_for_no_other_one_that_a_link_joins_to_it() {
    for (is_first, of_the_shop) in [(true, true), (true, false), (false, true), (false, false)] {
        let of = format!("by the old name: {is_first}, a clone of the shop: {of_the_shop}");
        let mut shop = Shop::new("kept-own-others");
        let zoo = shop.world.declare("zoo", (CLIENTS, "clients"), None);
        let _ = shop.watching().checkouts(None).below(&text(&zoo));
        for (one, project) in [("third", (SHOP, "shop")), ("fourth", (CLIENTS, "clients"))] {
            let one = shop.world.declare(one, project, None);
            let _ = shop.watching().checkouts(None).below(&text(&one));
        }
        shop.goes(Goes::Deleted);
        link_to_folder(&zoo, &shop.shop);
        is_met_behind_the_link(&mut shop, &zoo, is_first);
        let (goes, asked) = match of_the_shop {
            true => (("clone", (CLIENTS, "clients")), SHOP),
            false => (("zoo", (3, "mine")), CLIENTS),
        };
        shop.world.declare(goes.0, goes.1, None);
        shop.scan();
        let shown = asked_of_the_person(shop.watching());
        let shown: Vec<_> = shown.into_iter().map(|(project, _)| project).collect();
        assert_eq!(shown, [id(asked)], "{of}, the premise: {RULE}");
        shop.says(SaidOfMove::Moved);
        assert_eq!(asked_of_the_person(shop.watching()), [], "{of}: {RULE}");
        unlink(&shop.shop);
        shop.world.declare("shop", (SHOP, "shop"), None);
        for _ in 0..2 {
            shop.scan();
            let asked = asked_of_the_person(shop.watching());
            assert_eq!(asked, [], "{of}, it is back: {RULE}");
        }
    }
}

/// The drive of the old place is away with the link on it, and the checkout to which that led names another project. The
/// person is shown its file, and beside it that the one in the old place gives no answer. They are shown one that lost its
/// file as well.
#[test]
fn the_person_is_shown_a_checkout_that_gives_no_answer_though_its_link_leads_to_another() {
    let [shop, clients] = [SHOP, CLIENTS].map(|project| Some(id(project)));
    let mut tills = Tills::new("kept-own-shown", false);
    let lost = tills.world.declare("lost", (SHOP, "shop"), None);
    let _ = tills.watching().checkouts(None).below(&text(&lost));
    tills.scan();
    std::fs::remove_file(project_file(&lost)).expect("the file goes");
    tills.links(true);
    tills.scan();
    tills.is_silent(Silence::OfTheLink, true);
    tills.starts();
    tills.world.declare("far/till", (CLIENTS, "clients"), None);
    tills.scan();
    let third = FilesOnDisk.canonical(&tills.world.home.folder().join("third"));
    let third = file_of(&third.expect("the third"));
    let away = format!("{} {}", file_of(&tills.shop), moves::NO_ANSWER);
    let files = vec![
        (file_of(&tills.till), clients),
        (file_of(&lost), None),
        (away, None),
        (third, shop),
    ];
    let shown = asked_of_the_person(tills.watching());
    assert_eq!(shown, [(id(SHOP), files)], "the link is away: {RULE}");
}

/// The checkout behind the link names another project, and the person says that it moved. Then the person puts it back into
/// its old place. It is the same checkout, whichever name the registry had, so nobody is asked again.
#[test]
fn the_word_on_a_checkout_behind_a_link_holds_once_that_is_back_in_its_old_place() {
    for is_first in [true, false] {
        let (mut shop, left) = moved("kept-own-return", is_first);
        shop.world.declare("left", (CLIENTS, "clients"), None);
        shop.scan();
        shop.says(SaidOfMove::Moved);
        unlink(&shop.shop);
        std::fs::rename(&left, &shop.shop).expect("it comes back");
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            for _ in 0..2 {
                shop.scan();
                let of = format!("by the old name: {is_first}, a start: {start}");
                assert_eq!(asked_of_the_person(shop.watching()), [], "{of}: {RULE}");
                let waits = waits_in(&shop, CLIENTS, &shop.shop);
                assert!(!waits, "{of}: {RULE}");
            }
        }
    }
}

/// Who comes first to a checkout that took the place of a link, before a scan sees it.
#[derive(Clone, Copy, Debug)]
enum Comes {
    /// A session starts there.
    Session,
    /// A session that is there already calls a worker.
    Worker,
    /// Nobody. The person gives their word on another project, and the files are read for that.
    Word,
}

/// The checkout behind the link was let go, and the person puts another one in the place of the link. The file of that one
/// is not a file of the first, whoever comes to it before a scan does. So the first one stays let go and work there waits
/// for no file, over a start as well.
fn assert_nothing_is_learnt_from_the_next_checkout_in_the_old_place(by: Comes) {
    for is_first in [true, false] {
        let of = format!("{by:?}, by the old name: {is_first}");
        let (mut shop, left) = moved("kept-own-next", is_first);
        std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
        for one in ["zoo", "farm"] {
            let one = shop.world.declare(one, (CLIENTS, "clients"), None);
            let _ = shop.watching().checkouts(None).below(&text(&one));
        }
        std::fs::remove_file(project_file(&left)).expect("the file goes");
        shop.scan();
        shop.says(SaidOfMove::Gone);
        shop.scan();
        if matches!(by, Comes::Word) {
            shop.world.declare("farm", (3, "mine"), None);
            shop.scan();
        }
        unlink(&shop.shop);
        let next = shop.world.declare("shop", (5, "next"), None);
        match by {
            Comes::Session => drop(shop.watching().checkouts(None).below(&text(&next))),
            Comes::Worker => drop(shop.watching().grounds(None).stands(Some(&place(&next)))),
            Comes::Word => shop.says(SaidOfMove::Moved),
        }
        for start in [false, true] {
            if start {
                shop.starts_again();
            }
            for _ in 0..2 {
                shop.scan();
                let waits = [(CLIENTS, &left), (5, &next)]
                    .map(|(project, one)| waits_in(&shop, project, one));
                assert_eq!(waits, [false; 2], "{of}, a start: {start}: {RULE}");
                let asked = asked_of_the_person(shop.watching());
                assert_eq!(asked, [], "{of}, a start: {start}: {RULE}");
            }
        }
    }
}

#[test]
fn a_session_in_the_place_of_a_link_teaches_nothing_of_the_checkout_that_was_behind_it() {
    assert_nothing_is_learnt_from_the_next_checkout_in_the_old_place(Comes::Session);
}

#[test]
fn a_call_of_a_worker_in_the_place_of_a_link_teaches_nothing_of_the_checkout_that_was_behind_it() {
    assert_nothing_is_learnt_from_the_next_checkout_in_the_old_place(Comes::Worker);
}

#[test]
fn a_word_on_another_project_teaches_nothing_of_the_checkout_that_was_behind_a_link() {
    assert_nothing_is_learnt_from_the_next_checkout_in_the_old_place(Comes::Word);
}

/// The link leads to a checkout of a project that has no place yet, since no file declares its parent. The shop comes back
/// in its own place, and a session starts there before a scan does or after it. The checkout that was behind the link is one
/// of its own project still: once that has a place, work there goes on and nobody is asked of it.
#[test]
fn a_checkout_that_comes_back_in_the_place_of_a_link_takes_no_other_one_for_its_project() {
    for (is_first, is_quick) in EACH_ORDER {
        let of = format!("by the old name: {is_first}, at once: {is_quick}");
        let mut shop = Shop::new("kept-own-no-place");
        let mine = shop.world.declare("mine", (3, "mine"), Some("office"));
        let _ = shop.watching().checkouts(None).below(&text(&mine));
        shop.scan();
        shop.goes(Goes::Deleted);
        link_to_folder(&mine, &shop.shop);
        is_met_behind_the_link(&mut shop, &mine, is_first);
        unlink(&shop.shop);
        shop.world.declare("shop", (SHOP, "shop"), None);
        if !is_quick {
            shop.scan();
        }
        let own = text(&shop.shop);
        let _ = shop.watching().checkouts(None).below(&own);
        shop.scan();
        assert!(waits_in(&shop, 3, &mine), "no parent, {of}: {RULE}");
        let office = shop.world.declare("office", (4, "office"), None);
        let _ = shop.watching().checkouts(None).below(&text(&office));
        for _ in 0..2 {
            shop.scan();
            assert_eq!(asked_of_the_person(shop.watching()), [], "{of}: {RULE}");
            assert!(!waits_in(&shop, 3, &mine), "{of}: {RULE}");
        }
    }
}
