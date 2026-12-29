//! What was named before is asked for by the way to it: where nobody knows whose a link on that way is, all goes on as it
//! did, and what a repository's link leads to is no checkout for the word of the log or of a confirmation.

use hive_registry::file::Ways;

use super::a_link_in_its_place::To;
use super::a_link_of_a_repository::{Followed, SHARE, in_a_repository};
use super::gone_with_its_folder::{Goes, Shop};
use super::*;
use crate::daemon::placing::came::Came;
use crate::daemon::router::Asks;

impl Shop {
    /// The daemon starts over this disk, for a person who has a home elsewhere.
    fn starts_over(&mut self, asked: &Arc<Followed>) {
        self.starts_by(None, Arc::clone(asked) as _, Arc::clone(asked) as _);
    }

    /// The person changes a file of the home, and a scan reads it, so the policies are made anew. What it says is given.
    fn is_read_anew(&mut self) -> String {
        let now = self.world.clock.now().unix_millis();
        let text = format!("[default]\ntier = \"max\"\n# Written at {now}.\n");
        self.world.write("hive-home/router.toml", &text);
        self.scan().expect("a file changed")
    }

    /// Whether work of the project waits in the folder of the shop, for shadow mode and a launch. A worker goes by the
    /// place to which the link leads as well, where no repository keeps the link.
    fn filed_waits(&self) -> bool {
        let watching = self.watching.as_ref().expect("a daemon runs");
        let policies = watching.checkouts(None).policies();
        let given = policies.policy(&session(id(SHOP), self.began), Some(&text(&self.shop)));
        matches!(given, OfRoutes::Waits(_))
    }
}

/// A link in the place of the shop leads to the clone, and a third checkout declares the project as well. The daemon runs
/// over a disk that a test can silence. Work of the project in the shop goes by the clone where the link is the person's.
fn behind_a_link(mut shop: Shop) -> (Shop, PathBuf, Arc<Followed>) {
    let third = shop.world.declare("third", (SHOP, "shop"), None);
    let _ = shop.watching().checkouts(None).below(&text(&third));
    shop.scan();
    shop.goes(Goes::Deleted);
    shop.links(To::Clone);
    let asked = Arc::new(Followed::default());
    shop.starts_over(&asked);
    shop.scan();
    (shop, third, asked)
}

/// Work waits for the project file of the checkout to which a link of the person leads. Then nobody may know whose that
/// link is, before that file goes or over a start: the work goes on waiting, however often the policies are made anew, and
/// also once somebody knows it again. Work behind a link of a repository goes on as well as it did, by the other files.
#[test]
fn work_behind_a_link_goes_on_as_it_did_where_nobody_knows_whose_that_is() {
    for is_the_persons in [true, false] {
        for starts in [false, true] {
            let shop = if is_the_persons {
                Shop::new("kept-led-silent")
            } else {
                in_a_repository("kept-led-silent")
            };
            let (mut shop, _, asked) = behind_a_link(shop);
            let of = format!("the person's: {is_the_persons}, a start: {starts}");
            assert!(!shop.filed_waits(), "{of}: the premise");
            asked.refuses.store(!starts, Ordering::SeqCst);
            std::fs::remove_file(project_file(&shop.clone)).expect("the file goes");
            shop.scan();
            assert_eq!(shop.filed_waits(), is_the_persons, "{of}: {RULE}");
            // What was noted is written by the next scan.
            shop.scan();
            asked.refuses.store(true, Ordering::SeqCst);
            if starts {
                shop.starts_over(&asked);
                assert_eq!(shop.filed_waits(), is_the_persons, "{of}, at once: {RULE}");
                let said = shop.scan().unwrap_or_default();
                assert!(!said.contains("leads elsewhere"), "{of}: {said}: {RULE}");
            }
            for _ in 0..2 {
                shop.is_read_anew();
                assert_eq!(shop.filed_waits(), is_the_persons, "{of}: {RULE}");
            }
            asked.refuses.store(false, Ordering::SeqCst);
            for _ in 0..2 {
                shop.scan();
                assert_eq!(
                    shop.filed_waits(),
                    is_the_persons,
                    "{of}, it answers: {RULE}"
                );
            }
            shop.world.declare("clone", (SHOP, "shop"), None);
            shop.scan();
            assert!(!shop.filed_waits(), "{of}, the file is back: {RULE}");
        }
    }
}

/// The person turns the link while nobody knows whose it is. The work waits as it did, and goes by the new place with the
/// first scan that knows it, though no file changed. The scan says so once.
#[test]
fn work_goes_by_a_link_that_was_turned_once_somebody_knows_where_it_leads() {
    let (mut shop, third, asked) = behind_a_link(Shop::new("kept-led-turned"));
    std::fs::remove_file(project_file(&shop.clone)).expect("the file goes");
    shop.scan();
    asked.refuses.store(true, Ordering::SeqCst);
    unlink(&shop.shop);
    link_to_folder(&third, &shop.shop);
    shop.is_read_anew();
    assert!(shop.filed_waits(), "nobody knows it: {RULE}");
    asked.refuses.store(false, Ordering::SeqCst);
    let said = shop.scan().expect("it is said");
    assert!(said.contains("leads elsewhere now"), "{said}: {RULE}");
    assert!(!shop.filed_waits(), "{RULE}");
    for _ in 0..2 {
        assert_eq!(shop.scan(), None, "{RULE}");
    }
}

/// The link comes to a root, and the scan that finds it knows where it leads. Nobody knows it any more as the policies are
/// made after that scan: the work waits for the file there all the same, whether that went before the scan or in it.
#[test]
fn work_goes_by_a_link_that_the_scan_knew_before_the_policies_asked() {
    for goes_in_the_scan in [false, true] {
        let mut shop = Shop::new("kept-led-first");
        let third = shop.world.declare("third", (SHOP, "shop"), None);
        let _ = shop.watching().checkouts(None).below(&text(&third));
        let asked = Arc::new(Followed::default());
        shop.starts_over(&asked);
        let clone = project_file(&shop.clone);
        let file_goes = || std::fs::remove_file(&clone).expect("the file goes");
        if !goes_in_the_scan {
            file_goes();
        }
        shop.scan();
        assert!(!shop.filed_waits(), "the premise");
        shop.goes(Goes::Deleted);
        shop.links(To::Clone);
        let ways = Ways::new(asked.as_ref());
        let watching = shop.watching();
        watching.note_the_gone(&ways);
        if goes_in_the_scan {
            file_goes();
        }
        watching.moves.scan(&ways);
        asked.refuses.store(true, Ordering::SeqCst);
        assert!(shop.filed_waits(), "{goes_in_the_scan}: {RULE}");
    }
}

/// What stands where a link of the person stood.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Now {
    /// A link to another machine.
    LedAway,
    /// A link that a repository holds.
    Pulled,
    /// Nothing.
    Nothing,
}

/// The link leads to another machine by now, or is one of a repository, or it went. Each is an answer, though nothing is
/// asked for behind the first two: the work of the project goes by its other files.
#[test]
fn work_does_not_go_by_where_a_link_led_that_is_another_one_now() {
    for now in [Now::LedAway, Now::Pulled, Now::Nothing] {
        let (mut shop, _, asked) = behind_a_link(Shop::new("kept-led-away"));
        std::fs::remove_file(project_file(&shop.clone)).expect("the file goes");
        shop.scan();
        assert!(shop.filed_waits(), "{now:?}: the premise");
        match now {
            Now::LedAway => asked.says(&shop.shop, Some(SHARE)),
            Now::Pulled => {
                let git = shop.world.home.folder().join(".git");
                std::fs::create_dir(git).expect("the folder of a repository");
            }
            Now::Nothing => unlink(&shop.shop),
        }
        shop.scan();
        assert!(!shop.filed_waits(), "{now:?}: {RULE}");
        let led = shop.watching().moves.places().led.clone();
        assert!(led.is_empty(), "{now:?}: {led:?}: {RULE}");
    }
}

/// The file system fails with the kind of error of what it does not support, where the daemon asks whether a folder is one
/// of a repository. That is no answer, as any other error is none: the work waits on.
#[test]
fn an_error_of_the_file_system_is_no_answer_whatever_its_kind_is() {
    for kind in [io::ErrorKind::Unsupported, io::ErrorKind::Other] {
        let (mut shop, _, asked) = behind_a_link(Shop::new("kept-led-kind"));
        std::fs::remove_file(project_file(&shop.clone)).expect("the file goes");
        shop.scan();
        assert!(shop.filed_waits(), "{kind:?}: the premise");
        asked.refuses_by(kind);
        for _ in 0..2 {
            shop.scan();
            assert!(shop.filed_waits(), "{kind:?}: {RULE}");
        }
    }
}

/// A scan says of a link that it leads elsewhere where the person turned it, and not where it came, or where the file of an
/// older build does not say where it led. A start says nothing of one that leads where it led.
#[test]
fn a_link_is_said_to_lead_elsewhere_only_where_it_was_turned() {
    const TURNED: &str = "a link in the place of a checkout leads elsewhere now, and";
    const KNOWN: &str = "it is known now where a link in the place of a checkout leads, or";
    let mut shop = Shop::new("kept-led-said");
    let third = shop.world.declare("third", (SHOP, "shop"), None);
    let _ = shop.watching().checkouts(None).below(&text(&third));
    shop.scan();
    shop.goes(Goes::Deleted);
    shop.links(To::Clone);
    let says = |shop: &mut Shop, of: &str, says: &str| {
        let said = shop.scan().unwrap_or_else(|| panic!("{of}: {RULE}"));
        assert!(said.contains(says), "{of}: {said}: {RULE}");
        let other = if says == KNOWN { TURNED } else { KNOWN };
        assert!(!said.contains(other), "{of}: {said}: {RULE}");
        assert_eq!(shop.scan(), None, "{of}: {RULE}");
    };
    shop.starts_again();
    says(&mut shop, "it came", KNOWN);
    shop.watching = None;
    let kept = std::fs::read(shop.world.file()).expect("the file");
    let mut kept: serde_json::Value = serde_json::from_slice(&kept).expect("its form");
    for one in kept["checkouts"].as_array_mut().expect("the checkouts") {
        one.as_object_mut().expect("a checkout").remove("leads");
    }
    std::fs::write(shop.world.file(), kept.to_string()).expect("the file is written");
    shop.starts_again();
    says(&mut shop, "the file did not say it", KNOWN);
    unlink(&shop.shop);
    link_to_folder(&third, &shop.shop);
    says(&mut shop, "it was turned", TURNED);
    shop.starts_again();
    assert_eq!(shop.scan(), None, "it leads where it led: {RULE}");
    unlink(&shop.shop);
    says(&mut shop, "it went", KNOWN);
}

/// The link leads to another machine, where a checkout is a root of this daemon since a session started there. Work in the
/// old place does not go by that one, a scan does not call the link turned, and nothing there is asked for by it once the
/// old place is a root no more.
#[test]
fn work_does_not_go_by_a_link_to_a_root_on_another_machine() {
    let world = World::new("kept-led-far");
    let [shop, third] = ["shop", "third"].map(|one| world.declare(one, (SHOP, "shop"), None));
    let far = world.declare("far/web", (SHOP, "shop"), None);
    let asked = Arc::new(Followed::seen(SHARE, far.parent().expect("a folder")));
    let mut watching = world
        .start_on(Arc::clone(&asked) as _, Arc::clone(&asked) as _)
        .0;
    let there = Path::new(SHARE).join("web");
    for one in [&there, &shop, &third] {
        let _ = watching.checkouts(None).below(&text(one));
    }
    world.scan(&mut watching);
    let filed = session(id(SHOP), world.clock.now());
    std::fs::remove_dir_all(&shop).expect("the folder goes");
    link_to_folder(&far, &shop);
    world.scan(&mut watching);
    // The old place is a root yet, which the registry reads wherever it leads. That is no note of where work goes.
    assert!(watching.moves.places().led.is_empty(), "{RULE}");
    std::fs::remove_file(project_file(&far)).expect("the file goes");
    world.scan(&mut watching);
    for _ in 0..3 {
        let policies = watching.checkouts(None).policies();
        let given = policies.policy(&filed, Some(&text(&shop)));
        assert!(matches!(given, OfRoutes::By(_)), "{given:?}: {RULE}");
        assert_eq!(world.scan(&mut watching), None, "{RULE}");
    }
}

/// The checkout is no root and is not known to have gone, since the link led to one with its file. The link leads to
/// another machine then, and no scan asks for anything there.
#[test]
fn a_link_that_was_turned_to_another_machine_is_not_followed_by_a_scan() {
    let (mut shop, _, asked) = behind_a_link(Shop::new("kept-led-turned-away"));
    assert_eq!(shop.went(), None, "the premise");
    let roots = shop.watching().registry().repositories();
    assert!(!roots.contains(&shop.shop), "the premise: {roots:?}");
    asked.says(&shop.shop, Some(SHARE));
    asked.forgets();
    for _ in 0..2 {
        shop.scan();
        let behind = asked.behind(Path::new(SHARE), Path::new(SHARE));
        assert!(behind.is_empty(), "{behind:?}: {RULE}");
    }
}

/// The file has where a link leads that is in the place of a checkout, for as long as one is there.
#[test]
fn the_file_says_where_a_link_leads_while_it_is_there() {
    let mut shop = Shop::new("kept-led-form");
    let left = shop.world.home.folder().join("left");
    let leads = |shop: &mut Shop| {
        shop.scan();
        let kept = std::fs::read(shop.world.file()).expect("the file");
        let kept: serde_json::Value = serde_json::from_slice(&kept).expect("its form");
        let all = kept["checkouts"].as_array().expect("the checkouts");
        let of = |one: &&serde_json::Value| one["folder"] == text(&shop.shop).as_str();
        let one = all.iter().find(of).expect("the shop");
        one.get("leads").cloned()
    };
    assert_eq!(leads(&mut shop), None, "{RULE}");
    shop.goes(Goes::Linked);
    let to = FilesOnDisk.canonical(&left).expect("it stands");
    assert_eq!(leads(&mut shop), Some(json!(text(&to))), "{RULE}");
    unlink(&shop.shop);
    std::fs::rename(&left, &shop.shop).expect("the folder comes back");
    assert_eq!(leads(&mut shop), None, "{RULE}");
}

/// The home is named by a folder of this node and lies on a share, and so do the checkouts. The scans and the policies ask
/// beside the place where the home lies, so they agree on where the link leads: the work waits for the file there, and no
/// scan says that the link was turned.
#[test]
fn work_goes_by_a_link_beside_a_home_that_lies_on_a_share() {
    let world = World::new("kept-led-share");
    for one in ["clone", "shop", "third"] {
        world.declare(one, (SHOP, "shop"), None);
    }
    let real = world.home.folder();
    let asked = Arc::new(Followed::seen(SHARE, real));
    let mut watching = world.start_on(Arc::clone(&asked) as _, asked as _).0;
    let [clone, shop, third] = ["clone", "shop", "third"].map(|one| Path::new(SHARE).join(one));
    for one in [&clone, &shop, &third] {
        let _ = watching.checkouts(None).below(&text(one));
    }
    world.scan(&mut watching);
    let filed = session(id(SHOP), world.clock.now());
    std::fs::remove_dir_all(real.join("shop")).expect("the folder goes");
    link_to_folder(&real.join("clone"), &real.join("shop"));
    world.scan(&mut watching);
    std::fs::remove_file(project_file(&real.join("clone"))).expect("the file goes");
    world.scan(&mut watching);
    for _ in 0..3 {
        let policies = watching.checkouts(None).policies();
        let given = policies.policy(&filed, Some(&text(&shop)));
        assert_eq!(given, unknown(&clone), "{RULE}");
        assert_eq!(world.scan(&mut watching), None, "{RULE}");
    }
}

/// Files that say by which question they were asked.
#[derive(Default)]
struct Questions(Mutex<Vec<&'static str>>);

impl Questions {
    fn by<T>(&self, question: &'static str) -> io::Result<T> {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(question);
        Err(io::ErrorKind::TimedOut.into())
    }
}

impl Files for Questions {
    fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
        self.by("items")
    }
    fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
        self.by("stamp")
    }
    fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
        self.by("read")
    }
    fn canonical(&self, _: &Path) -> io::Result<PathBuf> {
        self.by("canonical")
    }
    fn entries(&self, _: &Path) -> io::Result<Vec<Item>> {
        self.by("entries")
    }
    fn standing(&self, _: &Path) -> io::Result<Standing> {
        self.by("standing")
    }
    fn read_here(&self, _: &Path) -> io::Result<Vec<u8>> {
        self.by("read_here")
    }
}

/// How each question about `path` fails, in the order of [`EACH`].
fn failed(files: &dyn Files, path: &Path) -> [Option<io::Error>; 7] {
    [
        files.items(path).err(),
        files.stamp(path).err(),
        files.read(path).err(),
        files.canonical(path).err(),
        files.entries(path).err(),
        files.standing(path).err(),
        files.read_here(path).err(),
    ]
}

/// The questions of [`Files`].
const EACH: [&str; 7] = [
    "items",
    "stamp",
    "read",
    "canonical",
    "entries",
    "standing",
    "read_here",
];

/// Each question about a path of this node goes on as it is: one that stood in for another would follow a link that this
/// one does not. None about a path on another machine does, but where the folder of the person leads.
#[test]
fn nothing_is_asked_of_another_machine_by_any_question() {
    let world = World::new("kept-near");
    let home = FilesOnDisk.canonical(world.home.folder()).expect("a home");
    let (files, person) = (Questions::default(), PathBuf::from(SHARE));
    let near = Near {
        files: &files,
        person: Some(&person),
        beside: Spelling::of(Disk.system(), &text(&home)),
    };
    let asked = || std::mem::take(&mut *files.0.lock().unwrap_or_else(PoisonError::into_inner));
    let is_not_asked = |error: Option<io::Error>| error.is_some_and(|error| NotAsked::is(&error));
    let here = failed(&near, &home.join("shop")).map(is_not_asked);
    assert_eq!(here, [false; 7], "{RULE}");
    assert_eq!(asked(), EACH, "{RULE}");
    let there = failed(&near, &person.join("shop")).map(is_not_asked);
    assert_eq!(there, [true; 7], "{RULE}");
    assert!(asked().is_empty(), "{RULE}");
    let _ = failed(&near, &person);
    assert_eq!(asked(), ["canonical"], "{RULE}");
}

/// The home has no file of the checkouts, so the log says them. A link of a repository stands in the place of one by then:
/// nothing is asked behind it, and what it leads to is no root. One of the person is followed.
#[test]
fn the_folders_of_the_log_are_asked_for_behind_no_link_of_a_repository() {
    for is_the_persons in [false, true] {
        let mut shop = if is_the_persons {
            Shop::new("kept-log-pulled")
        } else {
            in_a_repository("kept-log-pulled")
        };
        let own = shop.shop.clone();
        shop.world.recorded(1, &own);
        shop.watching = None;
        std::fs::remove_file(shop.world.file()).expect("the file goes");
        shop.goes(Goes::Moves);
        let there = shop.links(To::Copy).expect("it leads to a folder");
        let asked = Arc::new(Followed::default());
        shop.starts_over(&asked);
        shop.scan();
        let of = format!("the person's: {is_the_persons}");
        let behind = asked.behind(&own, &there);
        assert_eq!(
            behind.is_empty(),
            !is_the_persons,
            "{of}: {behind:?}: {RULE}"
        );
        let roots = shop.watching().registry().repositories();
        let read = is_the_persons.then_some(there);
        assert_eq!(roots, Vec::from_iter(read), "{of}: {RULE}");
    }
}

/// A session came to a checkout by a link that its repository always had. The log has the folder as the system resolved
/// it then as well, on whose way no link is, and the checkout is a root again. Where the link is the person's, it leads
/// where they turned it since.
#[test]
fn a_checkout_to_which_a_session_came_by_a_link_is_known_from_the_log() {
    for is_the_persons in [false, true] {
        let mut shop = if is_the_persons {
            Shop::new("kept-log-always")
        } else {
            in_a_repository("kept-log-always")
        };
        let by = shop.shop.with_file_name("by");
        link_to_folder(&shop.clone, &by);
        let clone = shop.clone.clone();
        let was = if is_the_persons {
            by.with_file_name("gone")
        } else {
            clone.clone()
        };
        (shop.world).recorded_on(ids().node, 1, (&by, Some(&was)));
        shop.watching = None;
        std::fs::remove_file(shop.world.file()).expect("the file goes");
        shop.starts_again();
        shop.scan();
        let roots = shop.watching().registry().repositories();
        assert_eq!(roots, [clone], "the person's: {is_the_persons}: {RULE}");
    }
}

/// A person confirmed the folder, or a session of it waits for its decision in shadow mode. By then a link stands there.
/// What one of a repository leads to is no root, and nothing is asked behind it, nor where nobody knows whose the link is.
/// One of the person is followed.
#[test]
fn a_folder_that_was_named_before_makes_nothing_behind_a_link_of_a_repository_a_root() {
    for is_confirmed in [true, false] {
        for (is_the_persons, refuses) in [(false, false), (true, false), (true, true)] {
            let mut shop = if is_the_persons {
                Shop::new("kept-named")
            } else {
                in_a_repository("kept-named")
            };
            let own = shop.shop.clone();
            let was = place(&own);
            shop.goes(Goes::Moves);
            shop.scan();
            let there = shop.links(To::Copy).expect("it leads to a folder");
            let asked = Arc::new(Followed::default());
            shop.watching = None;
            std::fs::remove_file(shop.world.file()).expect("the file goes");
            shop.starts_over(&asked);
            asked.forgets();
            asked.refuses.store(refuses, Ordering::SeqCst);
            let watching = shop.watching();
            if is_confirmed {
                watching.read_folders(std::slice::from_ref(&own));
            } else {
                let checkouts = watching.checkouts(None);
                let asks = Asks {
                    checkouts: checkouts.as_ref(),
                    places: asked.as_ref(),
                    came: &Came::default(),
                };
                asks.ask(&was).expect("the disk says it");
            }
            let of = format!("confirmed: {is_confirmed}, {is_the_persons}, {refuses}");
            let is_followed = is_the_persons && !refuses;
            let behind = asked.behind(&own, &there);
            assert_eq!(behind.is_empty(), !is_followed, "{of}: {behind:?}: {RULE}");
            let roots = watching.registry().repositories();
            let read = is_followed.then_some(there);
            assert_eq!(roots, Vec::from_iter(read), "{of}: {RULE}");
        }
    }
}
