//! A checkout whose folder is gone goes on to hold the sessions that began in it and are filed under no project, over a
//! restart as well: until when, which ones, and what stands in its place by then.

use std::sync::atomic::AtomicBool;

use hive_api::contract::project_moves::SaidOfMove;

use super::alike::{sides, words};
use super::*;

/// How a folder goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Goes {
    /// It moves.
    Moves,
    /// It is deleted.
    Deleted,
    /// It moves, and a link to its new place stands in the old one.
    Linked,
}

/// Two checkouts of the shop. The first session began in the second one while the file there did not load, so it is
/// filed under no project, and the file was mended since.
pub(super) struct Shop {
    pub(super) world: World,
    pub(super) shop: PathBuf,
    pub(super) clone: PathBuf,
    pub(super) watching: Option<Watching>,
    pub(super) began: Timestamp,
}

impl Shop {
    pub(super) fn new(name: &str) -> Self {
        let world = World::new(name);
        let [clone, shop] = ["clone", "shop"].map(|one| world.declare(one, (SHOP, "shop"), None));
        let broken = world.write("shop/.hive/project.toml", "id = ");
        assert!(broken.is_file());
        let mut watching = world.start_on_disk().0;
        for one in [&clone, &shop] {
            let _ = watching.checkouts(None).below(&text(one));
        }
        let began = world.clock.now();
        world.scan(&mut watching);
        world.declare("shop", (SHOP, "shop"), None);
        world.scan(&mut watching);
        Self {
            world,
            shop,
            clone,
            watching: Some(watching),
            began,
        }
    }

    pub(super) fn watching(&mut self) -> &mut Watching {
        self.watching.as_mut().expect("a daemon runs")
    }

    pub(super) fn scan(&mut self) -> Option<String> {
        let watching = self.watching.as_mut().expect("a daemon runs");
        self.world.scan(watching)
    }

    /// The daemon stops, and another one starts. What it says is given.
    pub(super) fn starts_again(&mut self) -> Queue {
        self.starts_on(Arc::new(FilesOnDisk))
    }

    fn starts_on(&mut self, files: Arc<dyn Files>) -> Queue {
        self.watching = None;
        let reader = Box::new(self.world.store.reader());
        let (watching, said) = self
            .world
            .start_within(files, Arc::new(Disk), reader, ANSWERED);
        self.watching = Some(watching);
        said
    }

    pub(super) fn goes(&self, goes: Goes) {
        let left = self.world.home.folder().join("left");
        match goes {
            Goes::Deleted => std::fs::remove_dir_all(&self.shop).expect("the folder goes"),
            Goes::Moves | Goes::Linked => {
                std::fs::rename(&self.shop, &left).expect("the folder goes");
            }
        }
        if goes == Goes::Linked {
            link_to_folder(&left, &self.shop);
        }
    }

    /// Whether a session of `project` that began at `began` waits in the folder of the shop: shadow mode, a worker and
    /// shadow mode again say the same.
    pub(super) fn waits(&self, project: ProjectId, began: Timestamp) -> bool {
        let watching = self.watching.as_ref().expect("a daemon runs");
        let given = sides(watching, &session(project, began), &place(&self.shop));
        let waits = given.map(|one| matches!(one, OfRoutes::Waits(_)));
        assert!(
            waits.iter().all(|one| *one == waits[0]),
            "{waits:?}: {RULE}"
        );
        waits[0]
    }

    /// Whether the first session waits.
    pub(super) fn first_waits(&self) -> bool {
        self.waits(ids().unfiled, self.began)
    }

    /// The hub says of the first session that it is in the shop and ended at `ended`, and a scan follows.
    pub(super) fn hears(&mut self, ended: Option<Timestamp>) {
        let first = in_folders(&[&self.shop], self.began, ended);
        self.watching().hears(&[first]);
        self.scan();
    }

    /// Until when the file names the shop, or `None` where it does not name it. A checkout that is not gone and one of
    /// which nobody knows it yet have no such time.
    pub(super) fn until(&self) -> Option<Option<Timestamp>> {
        let Found::Kept(kept) = read(&self.world.hive()) else {
            panic!("the file reads: {RULE}");
        };
        let times = kept.checkouts.get(&self.shop)?;
        Some(times.went.and_then(|went| went.until))
    }

    /// The times that the daemon noted of the shop.
    pub(super) fn times(&self) -> Times {
        let watching = self.watching.as_ref().expect("a daemon runs");
        times(&watching.since, &self.shop).expect("its times")
    }

    /// When the shop went.
    pub(super) fn went(&self) -> Option<Timestamp> {
        Some(self.times().went?.at)
    }

    pub(super) fn passes(&self, millis: u64) {
        let span = Span::from_millis(millis).expect("a time");
        self.world.clock.advance(span);
    }

    /// The person says of the one project that waits for their word that it is gone.
    pub(super) fn says_that_it_is_gone(&mut self) {
        self.says(SaidOfMove::Gone);
    }

    pub(super) fn says(&mut self, said: SaidOfMove) {
        let now = self.world.clock.now();
        let page = self.watching().moves.page(now);
        assert_eq!(page.items.len(), 1, "one waits: {RULE}");
        let sent = ConfirmMove {
            project: page.items[0].project,
            shown: page.items[0].shown.clone(),
            said,
        };
        // Each word is a command of its own.
        let before = self.watching().moves.held.lock().expect("the places");
        let nth = before.answers.len();
        drop(before);
        let command = format!("019af463-8f9b-7009-8203-{nth:012x}");
        let command = command.parse().expect("an id");
        let answer = self.watching().moves.confirm(command, sent);
        answer.expect("the person's word");
    }
}

/// A session that is filed under no project and was in `folders`.
pub(super) fn in_folders(folders: &[&Path], began: Timestamp, ended: Option<Timestamp>) -> Unfiled {
    Unfiled {
        folders: Some(folders.iter().map(|one| text(one)).collect()),
        began,
        ended,
    }
}

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// A session moves the checkout away in which it began, or deletes it, and has the daemon stop, before a scan saw it or
/// after. It waits as before, after the second start as well. A session of the project does not, since the other checkout
/// places it. So it is for the call of a worker in either: that checkout says which files held it.
#[test]
fn a_new_start_of_the_daemon_ends_no_wait_for_a_checkout_that_is_gone() {
    for goes in [Goes::Moves, Goes::Deleted, Goes::Linked] {
        for is_seen in [false, true] {
            let mut shop = Shop::new("kept-gone-again");
            assert!(shop.first_waits(), "the premise");
            shop.goes(goes);
            if is_seen {
                shop.scan();
                assert!(shop.first_waits(), "{goes:?}: {RULE}");
            }
            for start in ["the first start", "the second"] {
                shop.starts_again();
                let when = format!("{goes:?}, seen: {is_seen}, {start}");
                assert!(shop.first_waits(), "{when}: {RULE}");
                shop.scan();
                assert!(shop.first_waits(), "{when}, a scan later: {RULE}");
                let of_shop = shop.waits(id(SHOP), shop.began);
                assert!(!of_shop, "{when}, one of the shop: {RULE}");
                let grounds = shop.watching().grounds(None);
                let stands = grounds.stands(Some(&place(&shop.shop)));
                assert!(!stands.is_nowhere, "{when}: {RULE}");
            }
        }
    }
}

/// The same, and another session was in the checkout at its new place before the link came. The registry holds the two
/// for one while the link stands. The first session waits all the same, also once the link went.
#[test]
fn a_new_start_ends_no_wait_where_the_copy_was_a_checkout_before_the_link() {
    // By the order of the names either place is read first.
    for name in ["left", "zoo"] {
        let mut shop = Shop::new("kept-gone-copy");
        let copy = shop.world.home.folder().join(name);
        std::fs::rename(&shop.shop, &copy).expect("the checkout moves");
        let copy = FilesOnDisk.canonical(&copy).expect("the new place");
        shop.scan();
        let _ = shop.watching().checkouts(None).below(&text(&copy));
        shop.scan();
        link_to_folder(&copy, &shop.shop);
        shop.scan();
        for start in ["none", "the first", "the second", "none, the link went"] {
            match start {
                "none" => {}
                "none, the link went" => unlink(&shop.shop),
                _ => drop(shop.starts_again()),
            }
            for when in ["at once", "a scan later"] {
                let of = format!("{name}, start: {start}, {when}");
                assert!(shop.first_waits(), "{of}: {RULE}");
                shop.scan();
            }
        }
    }
}

/// Links lead from two kept checkouts to a third one. That one is a root by its own name alone, and it is a checkout since
/// the earliest time of the three: a link that is read before it is a root counts, and so does one that is read later. So
/// it is where nobody noted it before.
#[test]
fn a_checkout_to_which_links_of_others_lead_is_one_since_the_earliest_time() {
    for is_noted in [true, false] {
        let world = World::new("kept-gone-two-names");
        let copy = world.declare("copy", (SHOP, "shop"), None);
        let [link, later] = ["shop", "till"].map(|name| copy.with_file_name(name));
        for one in [&link, &later] {
            link_to_folder(&copy, one);
        }
        let (watching, _) = world.start_on_disk();
        let looking = watching.looking().expect("a home by a name");
        let all = [(&copy, at(-1)), (&link, at(-2)), (&later, at(-3))];
        for (one, since) in all.into_iter().skip(usize::from(!is_noted)) {
            times_of(&watching.since).insert(one.clone(), Times::from(since));
        }
        let first = [&copy, &link].into_iter().skip(usize::from(!is_noted));
        for one in first {
            let Looked::Read(read) = looking.look(one) else {
                panic!("it is no root yet: {RULE}");
            };
            looking.those_read().extend(read);
        }
        looking.add_those_read();
        let only = std::slice::from_ref(&copy);
        assert_eq!(watching.registry().repositories(), only);
        assert_eq!(noted(&watching.since, &copy), Some(at(-2)), "{RULE}");

        let is_settled = matches!(looking.look(&later), Looked::Settled);
        assert!(is_settled, "it is a root by now: {RULE}");
        assert_eq!(watching.registry().repositories(), only);
        assert_eq!(noted(&watching.since, &copy), Some(at(-3)), "{RULE}");
    }
}

/// The folder of a kept checkout got another case since, where the system knows no case. It is the same checkout, since
/// the same time, and the file names it once.
#[test]
fn a_checkout_whose_folder_got_another_case_is_the_same_one() {
    let world = World::new("kept-gone-case");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    let shouted = shop.with_file_name("SHOP");
    if !shouted.exists() {
        return;
    }
    let mut watching = world.start_on_disk().0;
    let _ = watching.checkouts(None).below(&text(&shop));
    times_of(&watching.since).insert(shouted.clone(), Times::from(at(-2)));
    let looking = watching.looking().expect("a home by a name");
    assert!(matches!(looking.look(&shouted), Looked::Settled), "{RULE}");
    assert_eq!(noted(&watching.since, &shop), Some(at(-2)), "{RULE}");
    world.scan(&mut watching);
    assert_eq!(world.kept(), std::slice::from_ref(&shop), "{RULE}");
    // It stands, so the words of a wait there do not say that it is gone.
    let stands = watching.grounds(None).stands(Some(&place(&shop)));
    let (ways, way_out) = stands.ways_and_way_out(ids().unfiled, Some(at(1)));
    let waits = ways.waits.clone().map(OfRoutes::Waits);
    assert_eq!((waits, way_out), (Some(unknown(&shop)), None), "{RULE}");
    // So it does where it lost its project file: no link stands there, and work in it waits for that.
    std::fs::remove_file(project_file(&shop)).expect("the file goes");
    let _ = looking.look(&shouted);
    assert_eq!(went(&watching.since, &shouted), None, "{RULE}");
}

/// The person deletes a worktree, and later the emptied folder of the worktrees as well. The worktree is known to have
/// gone, so it is on no drive that is away: a start says nothing of it, work of its project goes by another checkout, or
/// waits for the word of the person where there is none, and what is filed under no project waits. Where nobody saw it
/// go, its drive may be away with all of them, and work in it waits until it is read.
#[test]
fn a_checkout_that_is_known_to_have_gone_is_on_no_drive_that_is_away() {
    for (is_seen, has_clone) in [(true, true), (true, false), (false, true)] {
        let world = World::new("kept-gone-above");
        let clone = has_clone.then(|| world.declare("clone", (SHOP, "shop"), None));
        let tree = world.declare("trees/shop", (SHOP, "shop"), None);
        let mut watching = world.start_on_disk().0;
        for one in clone.iter().chain([&tree]) {
            let _ = watching.checkouts(None).below(&text(one));
        }
        world.scan(&mut watching);
        let [of_shop, of_none] =
            [id(SHOP), ids().unfiled].map(|project| session(project, world.clock.now()));
        std::fs::remove_dir_all(&tree).expect("the worktree goes");
        let of = format!("seen: {is_seen}, another checkout: {has_clone}");
        let asks = |watching: &mut Watching, when: &str| {
            let waits = |facts| {
                let given = sides(watching, facts, &place(&tree));
                given.map(|one| matches!(one, OfRoutes::Waits(_)))
            };
            assert_eq!(waits(&of_none), [true; 3], "{of}, {when}: {RULE}");
            let is_held = !is_seen || !has_clone;
            assert_eq!(waits(&of_shop), [is_held; 3], "{of}, {when}: {RULE}");
            let stands = watching.grounds(None).stands(Some(&place(&tree)));
            let (ways, way_out) = stands.ways_and_way_out(ids().unfiled, Some(of_none.started_at));
            if is_seen && !has_clone {
                // Its words name the way out themselves.
                let is_gone = matches!(ways.waits, Some(Why::Moved { now: Now::Gone, .. }));
                assert!(is_gone, "{of}, {when}: {:?}: {RULE}", ways.waits);
            } else {
                let way_out = way_out.expect("a way out");
                let is_gone = way_out.contains("is gone with its folder");
                assert_eq!(is_gone, is_seen, "{of}, {when}: {way_out}");
            }
            let page = watching.moves.page(world.clock.now());
            let files = page.items.iter().flat_map(|one| &one.files);
            let is_silent = files
                .into_iter()
                .any(|one| one.file.contains(moves::NO_ANSWER));
            assert!(!is_silent, "{of}, {when}: {RULE}");
            world.scan(watching);
        };
        if is_seen {
            world.scan(&mut watching);
            asks(&mut watching, "it went");
        }
        std::fs::remove_dir(tree.parent().expect("above")).expect("the folder above goes");
        if is_seen {
            world.scan(&mut watching);
            asks(&mut watching, "the folder above went");
        }
        for start in ["the first start", "the second"] {
            drop(watching);
            let said;
            (watching, said) = world.start_on_disk();
            let says_so = said.taken().contains("cannot be read");
            assert_eq!(says_so, !is_seen, "{of}, {start}: {RULE}");
            assert_eq!(away(&watching.remembered).len(), usize::from(!is_seen));
            asks(&mut watching, start);
            asks(&mut watching, "a scan later");
        }
    }
}

/// A session began in a plain folder before that was a checkout, so the checkout is none of its. It waits neither while
/// that one stands nor once it is gone, before a start and after one, and the file does not name the checkout for it.
#[test]
fn a_session_from_before_the_folder_was_a_checkout_does_not_wait_for_it() {
    for goes in [Goes::Moves, Goes::Deleted, Goes::Linked] {
        let world = World::new("kept-gone-before");
        let shop = world.home.folder().join("shop");
        std::fs::create_dir(&shop).expect("a plain folder");
        let mut watching = world.start_on_disk().0;
        world.scan(&mut watching);
        let before = world.clock.now();
        world.scan(&mut watching);
        let shop = world.declare("shop", (SHOP, "shop"), None);
        let clone = world.declare("clone", (SHOP, "shop"), None);
        for one in [&shop, &clone] {
            let _ = watching.checkouts(None).below(&text(one));
        }
        let came = world.clock.now();
        world.scan(&mut watching);
        let mut shop = Shop {
            world,
            shop,
            clone,
            watching: Some(watching),
            began: before,
        };
        // One that began as the folder became one is none of its either, and the next one is.
        let asks = |shop: &Shop, when: &str| {
            for (began, waits) in [(before, false), (came, false), (later(came, 1), true)] {
                let of = format!("{goes:?}, {when}, {began:?}");
                assert_eq!(shop.waits(ids().unfiled, began), waits, "{of}: {RULE}");
            }
        };
        asks(&shop, "it stands");
        shop.goes(goes);
        asks(&shop, "it went");
        shop.scan();
        asks(&shop, "a scan later");
        for start in ["the first start", "the second"] {
            shop.starts_again();
            asks(&shop, start);
            shop.scan();
            asks(&shop, start);
        }
        if goes != Goes::Linked {
            shop.hears(None);
            let until = shop.until().expect("the file names it");
            assert!(until.is_some(), "{goes:?}: {RULE}");
        }
    }
}

/// A session that began in the very moment of the scan that found the folder gone began before, and the next one after.
/// The time is that of the first such scan, whatever a later one finds.
#[test]
fn a_session_that_began_as_the_folder_went_waits() {
    let mut shop = Shop::new("kept-gone-moment");
    shop.goes(Goes::Moves);
    shop.scan();
    let went = shop.world.clock.now();
    std::fs::create_dir(&shop.shop).expect("a plain folder");
    for start in [false, true] {
        if start {
            shop.starts_again();
        }
        for _ in 0..2 {
            assert!(shop.waits(ids().unfiled, went), "{start}: {RULE}");
            assert!(!shop.waits(ids().unfiled, later(went, 1)), "{RULE}");
            shop.scan();
        }
    }
}

/// The disk, on which nobody may read one file, or a file comes as soon as the entries of its folder were asked for.
struct Odd {
    unread: Option<PathBuf>,
    comes: Option<(PathBuf, AtomicBool)>,
}

impl Files for Odd {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        FilesOnDisk.items(folder)
    }
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let entries = FilesOnDisk.entries(folder);
        if let Some((file, came)) = &self.comes
            && file.parent() == Some(folder)
            && !came.swap(true, Ordering::SeqCst)
        {
            let text = format!("id = \"{}\"\nname = \"shop\"\n", id(SHOP));
            std::fs::write(file, text)?;
        }
        entries
    }
    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        FilesOnDisk.stamp(file)
    }
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        FilesOnDisk.standing(path)
    }
    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        FilesOnDisk.canonical(path)
    }
    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.may_read(file)?;
        FilesOnDisk.read(file)
    }
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.may_read(file)?;
        FilesOnDisk.read_here(file)
    }
}

impl Odd {
    fn may_read(&self, file: &Path) -> io::Result<()> {
        let is_it = self.unread.as_deref() == Some(file);
        if is_it {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }
}

/// What stands in the place of a checkout that is gone and is none: a file, a folder with a file by the name of the
/// folder of its definitions, and a project file that nobody may read, of which nobody knows it. None has it come back:
/// the first session waits, a new one does not, and the time at which it went stays, after a start as well. A
/// project file that reads brings it back.
#[test]
fn what_is_no_checkout_in_the_place_of_one_that_is_gone_does_not_bring_it_back() {
    for place in [
        "a file",
        "a file by the name of a folder",
        "a folder by the name of a file",
        "a file unread",
    ] {
        let mut shop = Shop::new("kept-gone-no-file");
        let unread = project_file(&shop.shop);
        let odd = || Odd {
            unread: (place == "a file unread").then(|| unread.clone()),
            comes: None,
        };
        shop.starts_on(Arc::new(odd()));
        shop.goes(Goes::Moves);
        shop.scan();
        let gone = shop.went();
        assert!(gone.is_some(), "{RULE}");
        let file = match place {
            "a file" => shop.world.write("shop", "till"),
            "a file unread" => shop.world.write("shop/.hive/project.toml", "id = "),
            "a folder by the name of a file" => {
                std::fs::create_dir_all(&unread).expect("a folder of a test");
                unread.clone()
            }
            _ => shop.world.write("shop/.hive", "till"),
        };
        shop.passes(1);
        let new = shop.world.clock.now();
        for when in ["at once", "a scan later", "after a start", "after another"] {
            let of = format!("{place}, {when}");
            if when.starts_with("after") {
                shop.starts_on(Arc::new(odd()));
                let roots = shop.watching().registry().repositories();
                let is_a_root = roots.contains(&shop.shop);
                assert_eq!(is_a_root, place != "a file", "{of}: {RULE}");
            }
            assert!(shop.first_waits(), "{of}: {RULE}");
            assert!(!shop.waits(ids().unfiled, new), "{of}: {RULE}");
            shop.scan();
            assert_eq!(shop.went(), gone, "{of}");
            // It holds no work of the project in the other checkout either, though a problem stands there.
            let current = shop.watching().current();
            let mut problems = current.problems().iter();
            let is_wrong = problems.any(|one| Path::new(&one.file).starts_with(&shop.shop));
            assert!(is_wrong || place == "a file", "{of}, the premise");
            let other = shop.clone.clone();
            let elsewhere = unread_for(shop.watching(), &other);
            assert_eq!(elsewhere, Vec::<PathBuf>::new(), "{of}: {RULE}");
            assert!(shop.world.kept().contains(&shop.shop), "{of}: {RULE}");
        }
        if place == "a file unread" {
            shop.starts_again();
        } else {
            let gone = match file.is_dir() {
                true => std::fs::remove_dir(file),
                false => std::fs::remove_file(file),
            };
            gone.expect("it goes");
            shop.world.declare("shop", (SHOP, "shop"), None);
        }
        shop.scan();
        assert_eq!(shop.went(), None, "{place}");
    }
}

/// The project file comes back while a scan reads the files, too late for that one. The next scan finds the checkout back
/// and reads its file, so at no time is it a checkout that stands without its file, for which its project would wait.
#[test]
fn a_project_file_that_comes_back_while_a_scan_reads_is_found_by_the_next() {
    let mut shop = Shop::new("kept-gone-as-it-reads");
    shop.goes(Goes::Moves);
    shop.scan();
    std::fs::create_dir_all(shop.shop.join(".hive")).expect("a plain folder");
    let comes = (project_file(&shop.shop), AtomicBool::new(true));
    let odd = Arc::new(Odd {
        unread: None,
        comes: Some(comes),
    });
    let files = Arc::clone(&odd) as Arc<dyn Files>;
    shop.starts_on(files);
    shop.scan();
    let (file, came) = odd.comes.as_ref().expect("a file that comes");
    came.store(false, Ordering::SeqCst);
    assert!(!file.is_file(), "the premise");
    for is_back in [false, true] {
        shop.scan();
        assert!(file.is_file(), "it came as the files were read");
        let went = shop.went();
        assert_eq!(went.is_none(), is_back, "{RULE}");
        assert!(!shop.waits(id(SHOP), shop.began), "{is_back}: {RULE}");
    }
}

/// The end of a session ends its wait after thirty days, and an end that it takes back does not count. While nobody can
/// say whether it lives the checkout stays.
#[test]
fn a_checkout_that_is_gone_is_kept_while_its_session_lives_and_thirty_days_longer() {
    let mut shop = Shop::new("kept-gone-until");
    assert!(!shop.watching().asks_for_the_unfiled(), "nothing is gone");
    shop.goes(Goes::Moves);
    shop.scan();
    assert_eq!(shop.until(), Some(None), "nobody asked yet: {RULE}");
    shop.passes(400 * DAY_MS);
    shop.starts_again();
    shop.scan();
    assert_eq!(shop.until(), Some(None), "the hub did not answer: {RULE}");

    // It lives.
    assert!(shop.watching().asks_for_the_unfiled(), "{RULE}");
    shop.hears(None);
    assert_eq!(shop.until(), Some(None), "{RULE}");
    assert!(!shop.watching().asks_for_the_unfiled(), "once a minute");
    shop.passes(400 * DAY_MS);
    assert!(shop.watching().asks_for_the_unfiled(), "{RULE}");
    shop.hears(None);
    assert_eq!(shop.until(), Some(None), "{RULE}");

    // It ends, and goes on ten days later. The hub forgot the first end by then.
    let ended = shop.world.clock.now();
    shop.hears(Some(ended));
    let thirty_days = |from: Timestamp| Some(Some(later(from, 30 * DAY_MS)));
    assert_eq!(shop.until(), thirty_days(ended), "{RULE}");
    shop.passes(10 * DAY_MS);
    shop.watching().hears(&[]);
    shop.scan();
    assert_eq!(shop.until(), thirty_days(ended), "{RULE}");
    shop.hears(None);
    assert_eq!(shop.until(), Some(None), "it goes on: {RULE}");

    // It ends `lost` at its last event, a day before anybody says so.
    let last = shop.world.clock.now();
    shop.passes(DAY_MS);
    shop.watching().hears(&[]);
    let said = shop.world.clock.now();
    shop.scan();
    assert_eq!(shop.until(), thirty_days(said), "{RULE}");
    shop.hears(Some(last));
    assert_eq!(shop.until(), thirty_days(said), "{RULE}");

    // Twenty days later it was there for less than the minute between two questions.
    shop.passes(20 * DAY_MS);
    let ended = shop.world.clock.now();
    shop.passes(DAY_MS / 2);
    shop.hears(Some(ended));
    assert_eq!(shop.until(), thirty_days(ended), "{RULE}");

    // A time ahead of the clock puts it off for thirty days and no longer.
    shop.passes(DAY_MS);
    let now = shop.world.clock.now();
    shop.hears(Some(later(now, 400 * DAY_MS)));
    assert_eq!(shop.until(), thirty_days(now), "{RULE}");
    let ended = now;

    // The time is over, and a start alone forgets nothing.
    shop.passes(31 * DAY_MS);
    shop.starts_again();
    shop.scan();
    assert_eq!(shop.until(), thirty_days(ended), "nobody asked: {RULE}");
    assert!(shop.first_waits(), "{RULE}");
    shop.watching().hears(&[]);
    shop.scan();
    assert_eq!(shop.until(), None, "{RULE}");
    // One that nobody saw for so long goes on after all, or is seen to have ended, as from a spool that waited.
    let ended = shop.world.clock.now();
    shop.hears(Some(ended));
    assert_eq!(shop.until(), thirty_days(ended), "{RULE}");
    shop.passes(31 * DAY_MS);
    shop.watching().hears(&[]);
    shop.scan();
    assert_eq!(shop.until(), None, "{RULE}");
    shop.hears(None);
    assert_eq!(shop.until(), Some(None), "{RULE}");
    shop.watching().hears(&[]);
    shop.scan();
    shop.passes(31 * DAY_MS);
    shop.watching().hears(&[]);
    shop.scan();
    assert_eq!(shop.until(), None, "{RULE}");

    // It comes back and goes again.
    shop.world.declare("shop", (SHOP, "shop"), None);
    shop.scan();
    assert_eq!(shop.until(), Some(None), "{RULE}");
    shop.goes(Goes::Deleted);
    shop.scan();
    assert_eq!(shop.until(), Some(None), "nobody asked yet: {RULE}");
    shop.watching().hears(&[]);
    shop.passes(31 * DAY_MS);
    shop.watching().hears(&[]);
    shop.scan();
    assert_eq!(shop.until(), None, "{RULE}");
    shop.starts_again();
    assert!(!shop.first_waits(), "{RULE}");
}

/// Which sessions keep the entry of a checkout that is gone: those that were in it, or in a folder below it, and began
/// while it was a checkout. One of which nobody knows the folder may be such a one.
#[test]
fn a_checkout_that_is_gone_is_kept_for_the_sessions_that_it_holds() {
    let mut shop = Shop::new("kept-gone-whose");
    shop.goes(Goes::Moves);
    shop.scan();
    let below = shop.shop.join("deep").join("down");
    let beside = shop.world.home.folder().join("shop-and-more");
    let now = shop.world.clock.now();
    let folder = shop.shop.clone();
    let began = shop.began;
    let nobody_knows = Unfiled {
        folders: None,
        began,
        ended: None,
    };
    let rows = [
        ("in it", in_folders(&[&folder], began, None), true),
        ("below it", in_folders(&[&below], began, None), true),
        (
            "from another folder",
            in_folders(&[&shop.clone, &folder], began, None),
            true,
        ),
        ("in a folder that nobody knows", nobody_knows, true),
        ("beside it", in_folders(&[&beside], began, None), false),
        (
            "above it",
            in_folders(&[shop.world.home.folder()], began, None),
            false,
        ),
        (
            "from before it was one",
            in_folders(&[&folder], ever(), None),
            false,
        ),
        ("as it went", in_folders(&[&folder], now, None), true),
        ("later", in_folders(&[&folder], later(now, 1), None), false),
    ];
    for (which, session, holds) in rows {
        shop.watching().hears(&[session]);
        shop.scan();
        let until = shop.until().expect("the file names it");
        assert_eq!(until.is_none(), holds, "{which}: {RULE}");
    }
}

/// The daemon says once of a checkout that is gone that sessions wait for it, and names it. It says nothing of one that
/// holds none or of which nobody knows it. It says it again after a new start, and where the checkout came back and goes
/// once more.
#[test]
fn the_daemon_says_that_sessions_wait_for_a_checkout_that_is_gone() {
    let mut shop = Shop::new("kept-gone-said");
    let said = shop.starts_again();
    shop.goes(Goes::Deleted);
    shop.scan();
    shop.watching().hears(&[]);
    let nobody_knows = Unfiled {
        folders: None,
        began: shop.began,
        ended: None,
    };
    shop.watching().hears(&[nobody_knows]);
    assert_eq!(said.taken(), "", "{RULE}");
    let mut said = said;
    for when in ["while it runs", "after a start", "as it goes again"] {
        match when {
            "after a start" => said = shop.starts_again(),
            "as it goes again" => {
                shop.world.declare("shop", (SHOP, "shop"), None);
                shop.scan();
                shop.goes(Goes::Deleted);
                shop.scan();
            }
            _ => {}
        }
        for _ in 0..2 {
            shop.hears(None);
        }
        let line = said.taken();
        let names = format!(
            "the checkout {} is gone with its folder",
            shop.shop.display()
        );
        assert!(line.contains(&names), "{when}: {line}");
        assert!(line.contains("and 1 sessions"), "{line}");
        assert_eq!(line.lines().count(), 1, "{line}");
    }
}

/// What stands in the place of a checkout that is gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Back {
    /// A folder without a project file.
    Plain,
    /// The checkout with its file.
    Whole,
    /// The checkout with a file that does not load.
    Broken,
}

/// The person deletes a checkout, and a folder of that name comes back. The first session waits on in each, and so does
/// one of which nobody knows when it began. A new one waits only where a project file is there that does not load, while
/// the daemon runs and after a restart, also where the folder comes while no daemon runs.
#[test]
fn a_new_session_in_the_place_of_a_checkout_that_is_gone_goes_by_what_stands_there() {
    for back in [Back::Plain, Back::Whole, Back::Broken] {
        for is_down in [false, true] {
            let mut shop = Shop::new("kept-gone-back");
            shop.goes(Goes::Moves);
            shop.scan();
            if is_down {
                shop.watching = None;
            }
            match back {
                Back::Plain => std::fs::create_dir(&shop.shop).expect("a plain folder"),
                Back::Whole => {
                    shop.world.declare("shop", (SHOP, "shop"), None);
                }
                Back::Broken => {
                    shop.world.write("shop/.hive/project.toml", "id = ");
                }
            }
            if is_down {
                shop.starts_again();
            }
            shop.passes(1);
            let began = shop.world.clock.now();
            for when in ["before a scan", "a scan later", "after a start"] {
                if when == "after a start" {
                    shop.starts_again();
                }
                let of = format!("{back:?}, {when}, while no daemon ran: {is_down}");
                assert!(shop.first_waits(), "{of}: {RULE}");
                let grounds = shop.watching().grounds(None);
                let stands = grounds.stands(Some(&place(&shop.shop)));
                let of_no_time = stands.ways(ids().unfiled, None);
                assert!(of_no_time.waits.is_some(), "{of}: {RULE}");
                let waits = shop.waits(ids().unfiled, began);
                // One that has its file files its sessions, so nobody asks for one of these.
                if back != Back::Whole {
                    assert_eq!(waits, back == Back::Broken, "{of}: {RULE}");
                }
                let of_shop = (session(id(SHOP), began), place(&shop.shop));
                let said = words(&shop.world, &of_shop.0, &of_shop.1);
                let says_so = matches!(said, OfRoutes::Waits(_));
                assert_eq!(says_so, back == Back::Broken, "the words, {of}: {said:?}");
                // A daemon that runs asks with its next scan whether the folder stands.
                if is_down || when != "before a scan" {
                    let waits = shop.waits(id(SHOP), began);
                    assert_eq!(waits, back == Back::Broken, "{of}: {RULE}");
                }
                shop.scan();
            }
        }
    }
}

/// A folder of another project holds the place of a worktree that the person deleted. A session that starts in a plain
/// folder there is filed under that project, and waits for the worktree neither.
#[test]
fn a_new_session_below_another_checkout_does_not_wait_for_one_that_was_there() {
    let world = World::new("kept-gone-below");
    let clients = world.declare("clients", (CLIENTS, "clients"), None);
    let tree = world.declare("clients/trees/shop", (SHOP, "shop"), None);
    let mut watching = world.start();
    for one in [&clients, &tree] {
        let _ = watching.checkouts(None).below(&text(one));
    }
    world.scan(&mut watching);
    std::fs::remove_dir_all(&tree).expect("the worktree goes");
    world.scan(&mut watching);
    std::fs::create_dir(&tree).expect("a plain folder");
    let of_clients = session(id(CLIENTS), world.clock.now());
    for when in ["at once", "a scan later", "after a start"] {
        if when == "after a start" {
            watching = world.start();
        }
        for given in sides(&watching, &of_clients, &place(&tree)) {
            assert!(
                matches!(given, OfRoutes::By(_)),
                "{when}: {given:?}: {RULE}"
            );
        }
        world.scan(&mut watching);
    }
}

/// A worktree of the same name is made anew, and a session starts in it before a scan read its file. The session is
/// filed by that file, and the hub takes it with the next scan.
#[test]
fn a_session_in_a_checkout_that_is_made_anew_is_filed_by_its_file_at_once() {
    for is_down in [false, true] {
        let mut shop = Shop::new("kept-gone-anew");
        shop.goes(Goes::Deleted);
        shop.scan();
        if is_down {
            shop.starts_again();
        }
        shop.world.declare("shop", (CLIENTS, "clients"), None);
        let folder = text(&shop.shop);
        let declared = shop.watching().checkouts(None).below(&folder);
        let folder = Spelling::of(Disk.system(), &folder);
        let filed = declared.and_then(|declared| declared.declared(ids().node, &folder));
        assert_eq!(filed, Some(id(CLIENTS)), "{is_down}: {RULE}");
        let said = shop.scan().expect("the hub takes it");
        assert!(said.contains("the definition files changed (1"), "{said}");
        assert!(shop.first_waits(), "{RULE}");
    }
}

/// A main checkout went and is made anew while no daemon runs. A start reads it with its worktree, before it comes to it by
/// itself, and it is a checkout again at once.
#[test]
fn a_main_checkout_that_a_start_reads_with_its_worktree_is_one_again() {
    let world = World::new("kept-gone-main");
    let main = world.declare("main", (SHOP, "shop"), None);
    let tree = world.worktree_of(&main, "tree", (SHOP, "shop"), None);
    let (watching, _) = world.start_on_disk();
    let went = Some(Went {
        at: at(-1),
        until: None,
    });
    let since = at(-2);
    times_of(&watching.since).insert(main.clone(), Times { since, went });
    let looking = watching.looking().expect("a home by a name");
    let Looked::Read(read) = looking.look(&tree) else {
        panic!("it is no root yet: {RULE}");
    };
    looking.those_read().extend(read);
    looking.add_those_read();
    assert!(watching.registry().repositories().contains(&main));
    let known = times(&watching.since, &main);
    assert_eq!(known, Some(Times::from(since)), "{RULE}");
}

/// Another repository is cloned to the path of a worktree that the person deleted. The home knows which project the
/// worktree declared, after a start as well, so work of the other project there waits for the word of the person, and goes
/// once they gave it.
#[test]
fn a_checkout_of_another_project_in_the_place_of_one_that_is_gone_asks_for_the_word() {
    for starts in [0, 2] {
        let mut shop = Shop::new("kept-gone-another");
        shop.goes(Goes::Deleted);
        shop.scan();
        for _ in 0..starts {
            shop.starts_again();
            shop.scan();
        }
        shop.world.declare("shop", (CLIENTS, "clients"), None);
        let folder = text(&shop.shop);
        let _ = shop.watching().checkouts(None).below(&folder);
        shop.scan();
        let new = shop.world.clock.now();
        assert!(shop.waits(id(CLIENTS), new), "{starts} starts: {RULE}");
        assert!(!shop.waits(id(SHOP), new), "{starts} starts: {RULE}");
        shop.says(SaidOfMove::Moved);
        for when in ["at once", "after a start"] {
            if when == "after a start" {
                shop.starts_again();
            }
            assert!(!shop.waits(id(CLIENTS), new), "{starts}, {when}: {RULE}");
            shop.scan();
        }
    }
}

/// The person says that the project is gone which that checkout alone declared. That ends the wait at once, and the file
/// names the checkout no more.
#[test]
fn the_word_that_its_project_is_gone_lets_a_checkout_go_that_is_gone() {
    let mut shop = Shop::new("kept-gone-word");
    std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
    shop.goes(Goes::Deleted);
    shop.scan();
    shop.starts_again();
    shop.scan();
    assert!(shop.first_waits(), "{RULE}");
    shop.says_that_it_is_gone();
    for when in ["at once", "after a start"] {
        if when == "after a start" {
            shop.starts_again();
        }
        assert!(!shop.first_waits(), "{when}: {RULE}");
        shop.scan();
        assert_eq!(shop.world.kept(), Vec::<PathBuf>::new(), "{when}: {RULE}");
    }
}

/// Of more checkouts that are gone than the file names, those go first whose sessions ended first. One with a session
/// that lives is not among them, and neither is one that is not gone.
#[test]
fn the_file_names_so_many_checkouts_that_are_gone_and_each_that_holds_a_live_session() {
    let went = |at_minute: i64, until: Option<Timestamp>| Times {
        since: at(0),
        went: Some(Went {
            at: at(at_minute),
            until,
        }),
    };
    let one = |number: usize| PathBuf::from(format!("checkout-{number:03}"));
    let more = 3;
    let mut held: BTreeMap<PathBuf, Times> = (0..GONE_MOST + more)
        .map(|number| {
            let minutes = i64::try_from(number).expect("a number");
            // The first of them went last.
            (one(number), went(1, Some(at(10_000 - minutes))))
        })
        .collect();
    held.insert(one(900), Times::from(at(0)));
    assert_eq!(within_the_most(&mut held), more, "{RULE}");
    assert_eq!(held.len(), GONE_MOST + 1, "{RULE}");
    for number in GONE_MOST..GONE_MOST + more {
        assert!(!held.contains_key(&one(number)), "{number}: {RULE}");
    }

    // Two more hold a session that lives, so two others go.
    for number in [800, 801] {
        held.insert(one(number), went(0, None));
    }
    assert_eq!(within_the_most(&mut held), 2, "{RULE}");
    assert_eq!(held.len(), GONE_MOST + 1, "{RULE}");
    assert!(held.contains_key(&one(800)) && held.contains_key(&one(801)));
    assert!(!held.contains_key(&one(GONE_MOST - 1)), "{RULE}");

    for number in 1_000..1_000 + GONE_MOST {
        held.insert(one(number), went(0, None));
    }
    assert_eq!(within_the_most(&mut held), GONE_MOST - 2, "{RULE}");
    assert_eq!(
        held.len(),
        GONE_MOST + 3,
        "each that holds one stays: {RULE}"
    );
}

/// The daemon says once that more checkouts are gone than the file names.
#[test]
fn the_daemon_says_that_the_file_names_not_each_checkout_that_is_gone() {
    let world = World::new("kept-gone-many");
    let folder = world.home.folder();
    let all = (0..=GONE_MOST).map(|number| (folder.join(format!("tree-{number:03}")), at(0)));
    super::super::write(&world.hive(), &of(all.collect()), &|| true).expect("the file is written");
    let (mut watching, said) = world.start_on_disk();
    world.scan(&mut watching);
    assert_eq!(
        world.kept().len(),
        GONE_MOST + 1,
        "nobody asked yet: {RULE}"
    );
    watching.hears(&[]);
    for _ in 0..2 {
        world.scan(&mut watching);
        assert_eq!(world.kept().len(), GONE_MOST, "{RULE}");
    }
    let said = said.taken();
    assert!(said.contains("does not name 1 of them any more"), "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
}

/// The file has the times of a checkout only where it is gone, and a build that knows no such times reads the rest.
#[test]
fn the_file_says_when_a_checkout_went_and_nothing_of_the_others() {
    let mut shop = Shop::new("kept-gone-form");
    shop.goes(Goes::Deleted);
    shop.scan();
    let went = shop.world.clock.now();
    shop.watching().hears(&[]);
    let heard = shop.world.clock.now();
    shop.scan();
    let kept = std::fs::read(shop.world.file()).expect("the file");
    let kept: serde_json::Value = serde_json::from_slice(&kept).expect("its form");
    let of = |folder: &Path| {
        let all = kept["checkouts"].as_array().expect("the checkouts");
        let one = all
            .iter()
            .find(|one| one["folder"] == text(folder).as_str());
        one.expect("the checkout").clone()
    };
    let gone = of(&shop.shop);
    let until = later(heard, 30 * DAY_MS);
    assert_eq!(gone["gone"], json!(went), "{RULE}");
    assert_eq!(gone["until"], json!(until), "{RULE}");
    let other = of(&shop.clone);
    let names: Vec<&String> = other.as_object().expect("an object").keys().collect();
    assert_eq!(names, ["folder", "project", "since"], "{RULE}");
    assert_eq!(kept["version"], json!(VERSION), "{RULE}");
}
