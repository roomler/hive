//! A link stands in the place of a checkout that is gone. Whatever it leads to, the checkout goes on to hold the sessions
//! that began in it and are filed under no project: over a start, in whichever order that asks for what the file names,
//! and once the link went.

use hive_api::contract::project_moves::SaidOfMove;

use super::a_link_of_a_repository::{Followed, SHARE};
use super::alike::{Silent, sides};
use super::gone_with_its_folder::{Goes, Shop, in_folders};
use super::*;

/// What the link leads to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum To {
    /// Another checkout of the project that the home keeps.
    Clone,
    /// One of another project, which the home keeps as well.
    Zoo,
    /// The new place of the checkout, of which the home knows nothing.
    Copy,
    /// A folder that is no checkout.
    Plain,
    /// A folder without a project file below another checkout.
    Deep,
    /// Nothing.
    Nowhere,
}

/// How a start comes to the checkouts that the file names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Comes {
    /// As a daemon does, a few side by side.
    SideBySide,
    /// One after the other, by their names, or against them.
    InTurn { turned: bool },
    /// Each is read before the first of them is a root.
    AllRead { turned: bool },
}

pub(super) const ALL: [Comes; 5] = [
    Comes::SideBySide,
    Comes::InTurn { turned: false },
    Comes::InTurn { turned: true },
    Comes::AllRead { turned: false },
    Comes::AllRead { turned: true },
];

impl Shop {
    /// Puts a link in the place of the shop, which is gone, and gives the canonical folder to which that leads, where
    /// one is there.
    pub(super) fn links(&self, to: To) -> Option<PathBuf> {
        let home = self.world.home.folder();
        let to = match to {
            To::Clone => self.clone.clone(),
            To::Zoo => home.join("zoo"),
            To::Copy => home.join("left"),
            To::Plain => self.made("plain"),
            To::Deep => self.made("clone/deep"),
            To::Nowhere => self.made("nowhere"),
        };
        link_to_folder(&to, &self.shop);
        if to.ends_with("nowhere") {
            std::fs::remove_dir(&to).expect("the folder goes");
        }
        FilesOnDisk.canonical(&to).ok()
    }

    fn made(&self, name: &str) -> PathBuf {
        let folder = self.world.home.folder().join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    /// How many projects wait for the word of the person.
    fn asked(&mut self) -> usize {
        let now = self.world.clock.now();
        self.watching().moves.page(now).items.len()
    }

    /// The daemon stops, and another one starts, which comes to the checkouts in this way.
    pub(super) fn starts_as(&mut self, comes: Comes) {
        let (turned, all) = match comes {
            Comes::SideBySide => {
                self.starts_again();
                return;
            }
            Comes::InTurn { turned } => (turned, false),
            Comes::AllRead { turned } => (turned, true),
        };
        self.watching = None;
        let Found::Kept(kept) = read(&self.world.hive()) else {
            panic!("the file reads: {RULE}");
        };
        std::fs::remove_file(self.world.file()).expect("it is taken by hand");
        // The log records nothing, so this one asks for nothing itself.
        let mut watching = self.world.start_on_disk().0;
        self.world.scan(&mut watching);
        let mut order: Vec<PathBuf> = kept.checkouts.keys().cloned().collect();
        if turned {
            order.reverse();
        }
        // As where it read the file itself: the next scan writes what it holds.
        std::fs::remove_file(self.world.file()).expect("a file without a checkout");
        watching.remember(kept);
        let looking = watching.looking().expect("a home by a name");
        for one in order {
            match looking.look(&one) {
                Looked::Read(read) => looking.those_read().extend(read),
                Looked::Settled => remembered_no_more(&watching.remembered, &one),
                Looked::Later => looking.again(&one, watching.clock.now()),
            }
            if !all {
                looking.add_those_read();
            }
        }
        looking.add_those_read();
        self.watching = Some(watching);
    }
}

/// A session is filed under no project, moves its checkout away or deletes it, puts a link to another one in its place
/// and has the daemon stop. It waits as before, and so it does once the link went, for shadow mode, a worker and a launch
/// alike. The file goes on to name its checkout, and the registry has the other one by its own name alone. A session
/// of the project does not wait, nor does a new one in a plain folder that takes the place of the link.
#[test]
fn a_link_to_another_checkout_ends_no_wait_for_the_one_that_is_gone() {
    for to in [To::Clone, To::Zoo, To::Copy] {
        for is_seen in [false, true] {
            for comes in ALL {
                let mut shop = Shop::new("kept-link");
                let zoo = shop.world.declare("zoo", (CLIENTS, "clients"), None);
                let _ = shop.watching().checkouts(None).below(&text(&zoo));
                shop.scan();
                shop.goes(Goes::Moves);
                if is_seen {
                    shop.scan();
                }
                let there = shop.links(to).expect("it leads to a folder");
                let of = format!("{to:?}, seen before: {is_seen}, {comes:?}");
                assert_waits(&mut shop, &format!("{of}, before the start"));
                for start in ["the first start", "the second"] {
                    shop.starts_as(comes);
                    assert_waits(&mut shop, &format!("{of}, {start}"));
                    let roots = shop.watching().registry().repositories();
                    let names: BTreeSet<&PathBuf> = roots.iter().collect();
                    let known = BTreeSet::from([&shop.clone, &zoo, &there]);
                    assert_eq!(names, known, "{of}, {start}: {RULE}");
                }

                unlink(&shop.shop);
                assert_waits(&mut shop, &format!("{of}, the link went"));
                std::fs::create_dir(&shop.shop).expect("a plain folder");
                shop.passes(1);
                let new = shop.world.clock.now();
                for when in ["at once", "a scan later", "after a start"] {
                    if when == "after a start" {
                        shop.starts_as(comes);
                    }
                    assert_waits(&mut shop, &format!("{of}, a plain folder, {when}"));
                    assert!(!shop.waits(ids().unfiled, new), "{of}, {when}: {RULE}");
                }
            }
        }
    }
}

/// The first session of the shop waits, now and after a scan, by all three sides, and the file names its checkout. One of
/// the project does not, which another checkout declares.
pub(super) fn assert_waits(shop: &mut Shop, of: &str) {
    for when in ["at once", "a scan later"] {
        assert!(shop.first_waits(), "{of}, {when}: {RULE}");
        assert!(!shop.waits(id(SHOP), shop.began), "{of}, {when}: {RULE}");
        let grounds = shop.watching().grounds(None);
        let stands = grounds.stands(Some(&place(&shop.shop)));
        assert!(!stands.is_nowhere, "{of}, {when}: {RULE}");
        shop.scan();
        assert!(shop.world.kept().contains(&shop.shop), "{of}: {RULE}");
    }
}

/// The same where the link leads to no checkout: the one that is gone stays so, and a new session is none of its. A worker
/// waits for another one below which the link leads.
#[test]
fn a_link_to_no_checkout_leaves_the_one_gone_that_is_gone() {
    for to in [To::Plain, To::Deep, To::Nowhere] {
        for comes in ALL {
            let mut shop = Shop::new("kept-link-plain");
            shop.goes(Goes::Moves);
            shop.scan();
            let gone = shop.went();
            assert!(gone.is_some(), "{RULE}");
            shop.links(to);
            shop.passes(1);
            let new = shop.world.clock.now();
            for start in ["none", "the first", "the second"] {
                if start != "none" {
                    shop.starts_as(comes);
                }
                let of = format!("{to:?}, {comes:?}, start: {start}");
                assert_waits(&mut shop, &of);
                let at = place(&shop.shop);
                let given = sides(shop.watching(), &session(ids().unfiled, new), &at);
                let waits = given.map(|one| matches!(one, OfRoutes::Waits(_)));
                // A worker runs where the link leads, below the other checkout.
                assert_eq!(waits, [false, to == To::Deep, false], "{of}: {RULE}");
                assert_eq!(shop.went(), gone, "{of}: {RULE}");
            }
            unlink(&shop.shop);
            assert_waits(&mut shop, &format!("{to:?}, {comes:?}, the link went"));
        }
    }
}

/// Nobody saw the checkout go before a link to no checkout stood in its place. It is gone with the next scan, or with the
/// start: a session of the project waits for its file no more, in either.
#[test]
fn a_checkout_is_gone_where_a_link_to_no_checkout_came_unseen() {
    for is_down in [false, true] {
        let mut shop = Shop::new("kept-link-unseen");
        if is_down {
            shop.watching = None;
        }
        shop.goes(Goes::Deleted);
        shop.links(To::Plain);
        if is_down {
            shop.starts_again();
        }
        shop.scan();
        let gone = shop.went();
        assert!(gone.is_some(), "no daemon ran: {is_down}: {RULE}");
        assert_waits(&mut shop, &format!("no daemon ran: {is_down}"));
        // It holds for thirty days, as one in whose place nothing stands.
        shop.hears(None);
        assert_eq!(shop.until(), Some(None), "{RULE}");
    }
}

/// Work of a project in the old folder goes by the checkout to which the link there leads, for shadow mode and a launch as
/// for a worker: it waits where that one lost its project file, though a third one declares the project.
#[test]
fn work_of_a_project_behind_a_link_goes_by_the_checkout_to_which_that_leads() {
    let mut shop = Shop::new("kept-link-filed");
    let third = shop.world.declare("third", (SHOP, "shop"), None);
    let _ = shop.watching().checkouts(None).below(&text(&third));
    shop.scan();
    shop.goes(Goes::Deleted);
    shop.links(To::Clone);
    shop.starts_again();
    shop.scan();
    let roots = shop.watching().registry().repositories();
    assert!(roots.contains(&third), "the third declares it: {RULE}");
    for has_file in [true, false, true] {
        if has_file {
            shop.world.declare("clone", (SHOP, "shop"), None);
        } else {
            std::fs::remove_file(project_file(&shop.clone)).expect("the file goes");
        }
        shop.scan();
        let waits = shop.waits(id(SHOP), shop.began);
        assert_eq!(waits, !has_file, "{RULE}");
        assert!(shop.first_waits(), "{has_file}: {RULE}");
    }
}

/// A checkout gave no answer as the daemon started. It answers later, and a link to no checkout stands in its place: it is
/// gone, which the daemon says, and work of its project does not wait for it.
#[test]
fn a_checkout_that_answers_late_with_a_link_in_its_place_is_said_to_be_gone() {
    let mut shop = Shop::new("kept-link-late");
    shop.watching = None;
    let silent = Arc::new(Silent::of(&shop.shop));
    let places = Arc::clone(&silent) as Arc<dyn Resolve>;
    let (watching, _) = shop.world.start_by(places);
    shop.watching = Some(watching);
    assert_eq!(away(&shop.watching().remembered).len(), 1, "{RULE}");
    shop.goes(Goes::Deleted);
    shop.links(To::Plain);
    silent.answers();
    shop.passes(60_000);
    let (_, looks) = shop.watching().scan_and_ask();
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    let said = shop.scan().expect("it is said");
    assert!(said.contains("1 kept checkouts are gone"), "{said}");
    assert_waits(&mut shop, "it answered");
}

/// A checkout in whose place a link stands is one again as it was once its folder is back, also where no session starts
/// there: its files are read with the next scan. Where one starts there first they are read at once.
#[test]
fn a_checkout_that_comes_back_in_the_place_of_a_link_is_read_again() {
    for (to, starts) in [
        (To::Clone, false),
        (To::Plain, false),
        (To::Clone, true),
        (To::Plain, true),
    ] {
        let mut shop = Shop::new("kept-link-back");
        let since = shop.times().since;
        shop.goes(Goes::Deleted);
        shop.links(to);
        shop.starts_again();
        shop.scan();
        unlink(&shop.shop);
        shop.world.declare("shop", (CLIENTS, "clients"), None);
        if starts {
            let folder = text(&shop.shop);
            let _ = shop.watching().checkouts(None).below(&folder);
        } else {
            shop.scan();
        }
        assert_eq!(shop.times(), Times::from(since), "{to:?}: {RULE}");
        let snapshot = shop.watching().current();
        let of = Origin::Root(Root::Repository(shop.shop.clone()));
        let declares = project::project_of(&snapshot, &of);
        assert_eq!(declares, Some(id(CLIENTS)), "{to:?}: {RULE}");
        assert!(shop.first_waits(), "{to:?}: {RULE}");
    }
}

/// A link leads from the old place of a checkout to its new one, and a session starts in the new one while the daemon
/// runs. The registry has the two for one, by the old name. Once the link went, the new place is a root by its own name:
/// its files are read on, and a session that is filed under no project there waits on.
#[test]
fn the_new_place_of_a_checkout_is_a_root_once_the_link_to_it_went() {
    let mut shop = Shop::new("kept-link-new-place");
    shop.goes(Goes::Linked);
    let copy = FilesOnDisk.canonical(&shop.world.home.folder().join("left"));
    let copy = copy.expect("the new place");
    shop.world.write("left/.hive/project.toml", "id = ");
    let _ = shop.watching().checkouts(None).below(&text(&copy));
    shop.passes(1);
    let new = shop.world.clock.now();
    let waits = |shop: &Shop| {
        let watching = shop.watching.as_ref().expect("a daemon runs");
        let given = sides(watching, &session(ids().unfiled, new), &place(&copy));
        given.map(|one| matches!(one, OfRoutes::Waits(_)))
    };
    shop.scan();
    assert_eq!(waits(&shop), [true; 3], "{RULE}");
    assert!(shop.world.kept().contains(&copy), "{RULE}");
    unlink(&shop.shop);
    for when in ["at once", "a scan later", "after a start"] {
        if when == "after a start" {
            shop.starts_again();
        }
        assert_eq!(waits(&shop), [true; 3], "{when}: {RULE}");
        shop.scan();
        let roots = shop.watching().registry().repositories();
        assert!(roots.contains(&copy), "{when}: {RULE}");
    }
}

/// The file of the new place loads as that session starts there, so it is a checkout since then, and none of a session
/// that began before. The link does not make it one since ever.
#[test]
fn the_new_place_of_a_checkout_is_one_since_a_session_started_there() {
    // From the first scan on the registry knows that its root leads to the new place, and has the two for one.
    for scans in [0, 1] {
        let mut shop = Shop::new("kept-link-new-since");
        shop.goes(Goes::Linked);
        for _ in 0..scans {
            shop.scan();
        }
        let copy = FilesOnDisk.canonical(&shop.world.home.folder().join("left"));
        let copy = copy.expect("the new place");
        shop.passes(1);
        let now = shop.world.clock.now();
        let _ = shop.watching().checkouts(None).below(&text(&copy));
        let since = noted(&shop.watching().since, &copy);
        assert_eq!(since, Some(now), "{scans} scans: {RULE}");
    }
}

/// The person says that the project is gone, and a link stands in the place of the checkout that declared it. That ends
/// the wait for it at once, and the file names it no more.
#[test]
fn the_word_that_its_project_is_gone_reaches_a_checkout_behind_a_link() {
    let mut shop = Shop::new("kept-link-word");
    std::fs::remove_dir_all(&shop.clone).expect("the other checkout goes");
    shop.goes(Goes::Deleted);
    shop.links(To::Plain);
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

/// Its words say what ends the wait, whatever stands in the place of the checkout.
#[test]
fn the_words_of_a_wait_name_the_checkout_that_is_gone_whatever_stands_in_its_place() {
    for to in [None, Some(To::Clone), Some(To::Plain)] {
        let mut shop = Shop::new("kept-link-words");
        shop.goes(Goes::Deleted);
        shop.scan();
        match to {
            None => std::fs::create_dir(&shop.shop).expect("a plain folder"),
            Some(to) => drop(shop.links(to)),
        }
        shop.scan();
        for start in [false, true] {
            if start {
                shop.starts_again();
                shop.scan();
            }
            let grounds = shop.watching().grounds(None);
            let stands = grounds.stands(Some(&place(&shop.shop)));
            let (ways, way_out) = stands.ways_and_way_out(ids().unfiled, Some(shop.began));
            let of = format!("{to:?}, after a start: {start}");
            let waits = ways.waits.clone().map(OfRoutes::Waits);
            assert_eq!(waits, Some(unknown(&shop.shop)), "{of}: {RULE}");
            let way_out = way_out.expect("a way out");
            let names = format!("The checkout {} is gone with", shop.shop.display());
            assert!(way_out.starts_with(&names), "{of}: {way_out}");
        }
    }
}

/// Two that are gone stand one in the other, and a link leads to a plain folder from the place of each. The words name
/// the one in which the session runs.
#[test]
fn the_words_of_a_wait_name_the_nearest_of_two_checkouts_that_are_gone() {
    let mut shop = Shop::new("kept-link-nested");
    let inner = shop.world.declare("shop/inner", (CLIENTS, "clients"), None);
    let _ = shop.watching().checkouts(None).below(&text(&inner));
    shop.scan();
    let began = shop.world.clock.now();
    shop.goes(Goes::Deleted);
    shop.scan();
    shop.made("clone/inner");
    shop.links(To::Clone);
    shop.starts_again();
    shop.scan();
    for one in [&shop.shop.clone(), &inner] {
        assert!(!shop.watching().registry().repositories().contains(one));
        let stands = shop.watching().grounds(None).stands(Some(&place(one)));
        let (ways, _) = stands.ways_and_way_out(ids().unfiled, Some(began));
        let waits = ways.waits.clone().map(OfRoutes::Waits);
        assert_eq!(waits, Some(unknown(one)), "{RULE}");
    }
}

/// The project file of a checkout names another project, so its work waits for the word of the person. The checkout moves
/// and leaves a link. A start asks on, in whichever way it comes to the checkouts, until the person gave their word.
#[test]
fn the_word_of_the_person_is_asked_on_where_a_link_leads_to_the_checkout() {
    for (is_seen, comes_back) in [(false, false), (true, false), (true, true)] {
        for comes in ALL {
            let mut shop = Shop::new("kept-link-word");
            shop.world.declare("shop", (CLIENTS, "clients"), None);
            shop.scan();
            assert_eq!(shop.asked(), 1, "{RULE}");
            shop.goes(Goes::Linked);
            if is_seen {
                shop.scan();
            }
            let left = FilesOnDisk.canonical(&shop.world.home.folder().join("left"));
            let left = place(&left.expect("the new place"));
            for start in ["the first start", "the second"] {
                shop.starts_as(comes);
                shop.scan();
                let of = format!("seen before: {is_seen}, {comes:?}, {start}");
                assert_eq!(shop.asked(), 1, "{of}: {RULE}");
                let new = session(id(CLIENTS), shop.world.clock.now());
                let given = sides(shop.watching(), &new, &left);
                let waits = given.map(|one| matches!(one, OfRoutes::Waits(_)));
                assert_eq!(waits, [true; 3], "{of}: {RULE}");
            }
            // The old name is held to that project as well, once the checkout is back there.
            if comes_back {
                unlink(&shop.shop);
                let left = shop.world.home.folder().join("left");
                std::fs::rename(left, &shop.shop).expect("it comes back");
                for start in [false, true] {
                    if start {
                        shop.starts_as(comes);
                    }
                    shop.scan();
                    let of = format!("seen before: {is_seen}, {comes:?}, {start}");
                    assert_eq!(shop.asked(), 1, "{of}: {RULE}");
                    let new = shop.world.clock.now();
                    assert!(shop.waits(id(CLIENTS), new), "{of}: {RULE}");
                }
            }
            shop.says(SaidOfMove::Moved);
            for start in [false, true] {
                if start {
                    shop.starts_as(comes);
                }
                shop.scan();
                assert_eq!(shop.asked(), 0, "{is_seen}, {comes:?}, {start}: {RULE}");
            }
        }
    }
}

/// A link leads to a checkout that declared another project itself. That one is held to its own, and nothing is asked.
#[test]
fn a_checkout_to_which_a_link_leads_is_held_to_the_project_that_it_declared() {
    for comes in ALL {
        let mut shop = Shop::new("kept-link-own");
        let zoo = shop.world.declare("zoo", (CLIENTS, "clients"), None);
        let _ = shop.watching().checkouts(None).below(&text(&zoo));
        shop.scan();
        shop.goes(Goes::Deleted);
        shop.links(To::Zoo);
        shop.starts_as(comes);
        shop.scan();
        assert_eq!(shop.asked(), 0, "{comes:?}: {RULE}");
        let new = session(id(CLIENTS), shop.world.clock.now());
        let given = sides(shop.watching(), &new, &place(&zoo));
        let waits = given.map(|one| matches!(one, OfRoutes::Waits(_)));
        assert_eq!(waits, [false; 3], "{comes:?}: {RULE}");
    }
}

/// A link to another machine stands in the place of a checkout that is gone. Nothing there is asked for because of it, by
/// the start or by a scan, and the checkout holds what it held.
#[test]
fn a_link_to_another_machine_in_the_place_of_a_checkout_is_not_followed() {
    let world = World::new("kept-link-led");
    let led = world.declare("led", (SHOP, "shop"), None);
    let mut watching = world.start_on_disk().0;
    let _ = watching.checkouts(None).below(&text(&led));
    world.scan(&mut watching);
    let first = session(ids().unfiled, world.clock.now());
    std::fs::remove_dir_all(&led).expect("the checkout goes");
    world.scan(&mut watching);
    let gone = went(&watching.since, &led);
    assert!(gone.is_some(), "{RULE}");
    drop(watching);

    let asked = Arc::new(Followed::default());
    asked.says(&led, Some(SHARE));
    let (mut watching, said) = world.start_on(Arc::clone(&asked) as _, Arc::new(LedAway));
    for _ in 0..2 {
        let policies = watching.checkouts(None).policies();
        assert_eq!(policies.policy(&first, Some(&text(&led))), unknown(&led));
        assert_eq!(went(&watching.since, &led), gone, "{RULE}");
        world.scan(&mut watching);
        assert_eq!(world.kept(), std::slice::from_ref(&led), "{RULE}");
    }
    let behind = asked.behind(&led, Path::new(SHARE));
    assert!(behind.is_empty(), "{behind:?}: {RULE}");
    assert_eq!(said.taken(), "", "it is on no drive that is away: {RULE}");
    // Which sessions it holds is asked as of any that is gone.
    let first = in_folders(&[&led], first.started_at, None);
    watching.hears(&[first]);
    assert!(said.taken().contains("and 1 sessions"), "{RULE}");
}
