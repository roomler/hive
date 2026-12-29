use std::io;

use hive_core::placement::Tier;
use hive_registry::file::{Disk as FilesOnDisk, Item, Stamp, Standing};
use hive_router::rules::stood::Now as At;
use hive_router::rules::ways::Why;
use hive_router::shadow::decide::request;
use hive_router::shadow::writer::OfRoutes;

use super::super::kept::tests::{
    CLIENTS, SHOP, World, asked, at, given, gone, id, ids, placed, session, text, tier, unknown,
};
use super::super::{OfFiles, Watching};
use super::*;

/// Where the rules are stated.
const RULE: &str = "the module doc of crates/hive/src/daemon/defined/moves.rs";

/// An id that no file of the home gives.
const NEW: u8 = 5;

fn command(number: u16) -> AnyUuid {
    let text = format!("019af463-8f9b-7000-8000-{number:012}");
    text.parse().expect("an id of a command")
}

/// A home that keeps the project of the clients with a pin and its own default tier, and a checkout of a shop
/// below it, where a session ran.
fn shop_of_clients(name: &str) -> (World, PathBuf, Watching) {
    let world = World::new(name);
    let pinned = "[default]\ntier = \"fast\"\n\n[[rule]]\nname = \"reviews\"\npin = true\nmatch = { kind = \"review\" }\ntier = \"max\"\n";
    world.write("hive-home/projects/clients/router.toml", pinned);
    let clients = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &clients);
    let shop = world.declare("shop", (SHOP, "shop"), Some("clients"));
    let mut watching = world.start();
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
    world.scan(&mut watching);
    (world, shop, watching)
}

fn page(watching: &Watching) -> Vec<ProjectMove> {
    watching.moves.page(at(9)).items
}

fn sent(shown: &ProjectMove, said: SaidOfMove) -> ConfirmMove {
    ConfirmMove {
        project: shown.project,
        shown: shown.shown.clone(),
        said,
    }
}

fn code(taken: Result<MoveAccepted, Problem>) -> ErrorCode {
    taken.expect_err(RULE).error
}

fn moved(to: &str) -> OfRoutes {
    OfRoutes::Waits(Why::Moved {
        project: ProjectPath::new("clients/shop").expect("a path"),
        now: At::At(ProjectPath::new(to).expect("a path")),
    })
}

/// A session that takes the parent out of its project file stays below its pins: its project waits, over a
/// restart too, until the person confirms the place that they were shown.
#[test]
fn a_project_waits_at_another_place_until_the_person_confirms_it() {
    let (world, shop, mut watching) = shop_of_clients("moves-moved");
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(page(&watching), [], "nothing moved");
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &shop), moved("shop"), "{RULE}");
    drop(watching);
    let mut watching = world.start();
    assert_eq!(given(&watching, &of_shop, &shop), moved("shop"), "{RULE}");

    let shown = page(&watching);
    let [shown] = shown.as_slice() else {
        panic!("one project waits: {shown:?}");
    };
    assert_eq!(shown.reference(), shown.shown);
    assert_eq!(shown.kept.path, "clients/shop");
    let [above] = shown.kept.above.as_slice() else {
        panic!("one project was above it: {shown:?}");
    };
    assert_eq!((above.path.as_str(), above.declared), ("clients", true));
    let pins = above.pins.iter().map(|pin| (pin.rule.as_str(), pin.tier));
    assert_eq!(pins.collect::<Vec<_>>(), [("reviews", Tier::Max)]);
    let there = ProjectPlace {
        path: "shop".to_owned(),
        above: Vec::new(),
    };
    assert_eq!(shown.now, Now::Moved { place: there });
    let file = kept::project_file(&shop).display().to_string();
    let files = [MoveFile {
        file,
        project: Some(id(SHOP)),
        path: Some("shop".to_owned()),
    }];
    assert_eq!(shown.files, files);

    // Another hash, and a word that does not fit.
    let mut other = sent(shown, SaidOfMove::Moved);
    other.shown =
        hive_core::body::BodyRef::try_from(format!("sha256:{}", "0".repeat(64))).expect("a hash");
    let refused = watching.moves.confirm(command(1), other);
    assert_eq!(code(refused), ErrorCode::CommandConflict);
    let refused = watching
        .moves
        .confirm(command(2), sent(shown, SaidOfMove::Gone));
    assert_eq!(code(refused), ErrorCode::CommandRefused);
    assert_eq!(given(&watching, &of_shop, &shop), moved("shop"));

    // The daemon keeps the policies that it made, and makes them anew after the word of the person.
    let kept = watching.checkouts(None);
    assert_eq!(asked(&*kept, &of_shop, &shop), moved("shop"));
    let confirms = sent(shown, SaidOfMove::Moved);
    let answer = (watching.moves.confirm(command(3), confirms.clone())).expect("the person's word");
    assert_eq!(answer.path.as_deref(), Some("shop"));
    assert_eq!(tier(asked(&*kept, &of_shop, &shop)), Tier::Standard);
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Standard);
    let said = world
        .scan(&mut watching)
        .expect("what waits is asked again");
    assert!(said.contains("clients/shop stands at shop now"), "{said}");
    assert_eq!(world.scan(&mut watching), None, "it is said once");
    drop(watching);

    // Over a restart the place is kept, and the same command has the same answer.
    let watching = world.start();
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Standard);
    assert_eq!(page(&watching), []);
    let again = watching.moves.confirm(command(3), confirms.clone());
    assert_eq!(again.expect("the same answer"), answer, "{RULE}");
    let another = sent(shown, SaidOfMove::Gone);
    let refused = watching.moves.confirm(command(3), another);
    assert_eq!(code(refused), ErrorCode::CommandConflict);
    let refused = watching.moves.confirm(command(4), confirms);
    assert_eq!(
        code(refused),
        ErrorCode::CommandConflict,
        "it waits no more"
    );
}

/// A worker and a launch go through the door by which shadow mode decides, before a restart and after it, and until
/// the word of the person.
#[test]
fn a_worker_and_a_launch_wait_where_a_session_does() {
    let (world, shop, mut watching) = shop_of_clients("moves-door");
    // What shadow mode says is asked last, since a worker may come before any session does.
    let all = |watching: &Watching, project: u8| {
        let waits = placed(watching, id(project), &shop);
        let shadow = given(watching, &session(id(project), at(1)), &shop);
        let shadow = Some(shadow).filter(|given| matches!(given, OfRoutes::Waits(_)));
        assert_eq!(waits, shadow, "{RULE}");
        waits
    };
    let above = |watching: &Watching| {
        let door = watching.grounds(None).stands(None).door;
        let stood = door.stood().get(&id(SHOP));
        stood.map(|stood| stood.above.clone())
    };
    assert_eq!(all(&watching, SHOP), None, "{RULE}");
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    assert_eq!(all(&watching, SHOP), Some(moved("shop")), "{RULE}");
    drop(watching);
    let mut watching = world.start();
    let waits = all(&watching, SHOP);
    assert_eq!(waits, Some(moved("shop")), "a restart: {RULE}");
    assert_eq!(above(&watching), Some(vec![id(CLIENTS)]), "{RULE}");
    let shown = page(&watching);
    let answer = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
    answer.expect("the person's word");
    assert_eq!(all(&watching, SHOP), None, "{RULE}");
    assert_eq!(above(&watching), Some(Vec::new()), "{RULE}");
    // Its file goes, while another checkout still declares the project at its place.
    let twin = world.declare("twin", (SHOP, "shop"), None);
    given(&watching, &session(id(SHOP), at(1)), &twin);
    std::fs::remove_file(kept::project_file(&shop)).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(all(&watching, SHOP), Some(unknown(&shop)), "{RULE}");
    std::fs::remove_dir_all(&twin).expect("the other checkout goes");
    // The checkout takes another id. Its new work waits for the project that it declared.
    world.declare("shop", (NEW, "mine"), None);
    world.scan(&mut watching);
    for project in [SHOP, NEW] {
        let waits = all(&watching, project);
        assert_eq!(waits, Some(gone("shop")), "{project}: {RULE}");
    }
}

/// A command says before a launch that it waits, by the place that the home keeps.
#[test]
fn the_words_before_a_launch_know_the_place_that_the_home_keeps() {
    let (world, shop, _) = shop_of_clients("moves-words");
    let of_shop = session(id(SHOP), at(1));
    let words = || {
        let files = OfFiles::read(&world.hive(), ids(), &FilesOnDisk, None);
        let files = files.with_the_checkout_of(&text(&shop), &FilesOnDisk);
        files.policy(&files.snapshot(), &request(&of_shop), &text(&shop))
    };
    assert_eq!(tier(words()), Tier::Fast, "{RULE}");
    world.declare("shop", (SHOP, "shop"), None);
    assert_eq!(words(), moved("shop"), "{RULE}");
}

/// The clients of the home, whose routes are the pin, a main checkout with the shop below them, and a worktree of it
/// whose file names no parent.
fn worktree_of_clients(name: &str) -> (World, PathBuf, PathBuf) {
    let world = World::new(name);
    let pin = "[default]\ntier = \"fast\"\n";
    world.write("hive-home/projects/clients/router.toml", pin);
    let clients = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &clients);
    let main = world.declare("main", (SHOP, "shop"), Some("clients"));
    let tree = world.worktree_of(&main, "tree", (SHOP, "shop"), None);
    (world, main, tree)
}

/// A daemon before this one read a worktree and nothing of its main checkout, so the home keeps the place that the
/// worktree alone gave the shop. The start reads the main checkout, and the project waits, also in the worktree whose
/// file gives the kept place still. The person is shown both places, and with their word the pin holds from then on.
#[test]
fn a_place_that_a_worktree_alone_gave_is_shown_and_waits_for_the_person() {
    let (world, main, tree) = worktree_of_clients("moves-wrong");
    let mut places = Places::default();
    let stood = Stood {
        path: ProjectPath::new("shop").expect("a path"),
        above: Vec::new(),
    };
    places.stood.insert(id(SHOP), stood);
    places.declared.insert(tree.clone(), id(SHOP));
    let checkouts = BTreeMap::from([(tree.clone(), at(0))]);
    let contents = Contents::of(
        kept::tests::timed(checkouts),
        Arc::new(places),
        VecDeque::new(),
    );
    kept::write(&world.hive(), &contents, &|| true).expect("the file is written");

    let mut watching = world.start();
    let of_shop = session(id(SHOP), at(1));
    let waits = OfRoutes::Waits(Why::Moved {
        project: ProjectPath::new("shop").expect("a path"),
        now: At::At(ProjectPath::new("clients/shop").expect("a path")),
    });
    for folder in [&tree, &main] {
        assert_eq!(given(&watching, &of_shop, folder), waits, "{RULE}");
        let placed = placed(&watching, id(SHOP), folder);
        assert_eq!(placed.as_ref(), Some(&waits), "{RULE}");
    }
    let shown = page(&watching);
    let [shown] = shown.as_slice() else {
        panic!("one project waits: {shown:?}: {RULE}");
    };
    assert_eq!((shown.kept.path.as_str(), shown.files.len()), ("shop", 2));
    let Now::Moved { place } = &shown.now else {
        panic!("it stands elsewhere: {shown:?}: {RULE}");
    };
    assert_eq!(place.path, "clients/shop", "{RULE}");
    let answer = (watching.moves).confirm(command(1), sent(shown, SaidOfMove::Moved));
    let answer = answer.expect("the person's word");
    assert_eq!(answer.path.as_deref(), Some("clients/shop"), "{RULE}");
    world.scan(&mut watching);
    for _ in 0..2 {
        assert_eq!(page(&watching), [], "{RULE}");
        for folder in [&tree, &main] {
            assert_eq!(tier(given(&watching, &of_shop, folder)), Tier::Fast);
            assert_eq!(placed(&watching, id(SHOP), folder), None, "{RULE}");
        }
        drop(watching);
        watching = world.start();
    }
}

/// The file of a worktree that names another place moves nothing. The one of the main checkout moves the project,
/// also where a worktree still says what both said.
#[test]
fn the_file_of_a_main_checkout_moves_a_project_and_the_one_of_a_worktree_does_not() {
    let (world, main, tree) = worktree_of_clients("moves-worktree");
    let of_shop = session(id(SHOP), at(1));
    let mut watching = world.start();
    for parent in [Some("clients"), None, Some("clients")] {
        world.declare("tree", (SHOP, "shop"), parent);
        world.scan(&mut watching);
        assert_eq!(tier(given(&watching, &of_shop, &tree)), Tier::Fast);
        assert_eq!(page(&watching), [], "{parent:?}: {RULE}");
    }
    world.declare("main", (SHOP, "shop"), None);
    world.scan(&mut watching);
    for folder in [&tree, &main] {
        assert_eq!(given(&watching, &of_shop, folder), moved("shop"), "{RULE}");
    }
    let [shown] = page(&watching).try_into().expect("one project waits");
    assert!(matches!(shown.now, Now::Moved { .. }), "{RULE}: {shown:?}");
    world.declare("main", (SHOP, "shop"), Some("clients"));
    world.scan(&mut watching);
    assert_eq!(tier(given(&watching, &of_shop, &tree)), Tier::Fast);
    assert_eq!(page(&watching), [], "{RULE}");
}

/// A second file names another parent from the first reading on, whose routes give the tier of a session another model.
/// The file of a main checkout goes before the one of its worktree, so each session is decided by the pin. Between two
/// clones nothing decides, and no session is decided (`crates/hive/tests/routes_disagree.rs`).
#[test]
fn a_worktree_that_never_agreed_with_its_main_checkout_leaves_no_session_undecided() {
    for (second, is_decided) in [("tree", true), ("clone", false)] {
        let (world, main, tree) = worktree_of_clients("moves-never-agreed");
        let play =
            "[default]\ntier = \"fast\"\n\n[tiers.claude-code]\nfast = { model = \"m-play\" }\n";
        world.write("hive-home/projects/play/router.toml", play);
        let play = format!("id = \"{}\"\n", id(NEW));
        world.write("hive-home/projects/play/project.toml", &play);
        let second = world.declare(second, (SHOP, "shop"), Some("play"));
        let mut watching = world.start();
        for folder in [&second, &main] {
            watching.checkouts(None).below(&kept::tests::text(folder));
        }
        let of_shop = session(id(SHOP), at(1));
        for when in ["at first", "after a scan"] {
            for folder in [&main, &second] {
                let given = given(&watching, &of_shop, folder);
                let case = format!("{}, {when}: {given:?}: {RULE}", folder.display());
                assert_eq!(matches!(given, OfRoutes::By(_)), is_decided, "{case}");
                if is_decided {
                    assert_eq!(tier(given), Tier::Fast, "{case}");
                }
            }
            world.scan(&mut watching);
        }
        assert_eq!(second == tree, is_decided, "{RULE}");
        assert_eq!(page(&watching), [], "{RULE}");
    }
}

/// A checkout that a session brings between two scans has a place before anything asks for its policy. So a
/// file that changes before the next scan is held against what stood there.
#[test]
fn a_file_that_changes_before_the_first_scan_of_its_checkout_moves_nothing() {
    let world = World::new("moves-between");
    let clients = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &clients);
    let mut watching = world.start();
    let shop = world.declare("shop", (SHOP, "shop"), Some("clients"));
    watching.checkouts(None).below(&kept::tests::text(&shop));
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let shown = page(&watching);
    assert_eq!(shown.len(), 1, "{RULE}");
    assert_eq!(shown[0].kept.path, "clients/shop");
    assert!(matches!(shown[0].now, Now::Moved { .. }), "{shown:?}");
}

/// While the files disagree no place is a project's first one, whichever of them the registry reads first.
#[test]
fn a_project_has_no_place_until_its_files_agree_on_one() {
    let world = World::new("moves-first");
    let clients = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &clients);
    let one = world.declare("one", (SHOP, "shop"), Some("clients"));
    let two = world.declare("two", (SHOP, "shop"), None);
    let mut watching = world.start();
    let above = |watching: &Watching| {
        let places = watching.moves.see(&watching.current());
        let stood = places.stood.get(&id(SHOP));
        stood.map(|stood| stood.above.clone())
    };
    // Both are read before anything asks for a place: one alone agrees with itself.
    let checkouts = watching.checkouts(None);
    for checkout in [&one, &two] {
        checkouts.below(&kept::tests::text(checkout));
    }
    world.scan(&mut watching);
    assert_eq!(above(&watching), None, "{RULE}");
    world.declare("two", (SHOP, "shop"), Some("clients"));
    world.scan(&mut watching);
    assert_eq!(above(&watching), Some(vec![id(CLIENTS)]), "{RULE}");
}

/// The files are read again before a word is taken. What stood before that has its place by then, also a project
/// of a checkout that came since the last scan.
#[test]
fn a_confirmation_lets_no_other_project_move_unseen() {
    let (world, _, mut watching) = shop_of_clients("moves-beside");
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let shown = page(&watching);
    let new = world.declare("new", (NEW, "new"), Some("clients"));
    watching.checkouts(None).below(&kept::tests::text(&new));
    world.declare("new", (NEW, "new"), None);
    let answer = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
    answer.expect("the person's word");
    let waits: Vec<_> = (page(&watching).into_iter())
        .map(|waits| waits.kept.path)
        .collect();
    assert_eq!(waits, ["clients/new"], "{RULE}");
}

/// A session that ran in a folder before it was a checkout is unfiled work, and waits for no project of it.
#[test]
fn a_session_from_before_the_checkout_waits_for_no_project_of_it() {
    let world = World::new("moves-before");
    let clients = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &clients);
    let mut watching = world.start();
    (world.clock).set(at(5));
    let shop = world.declare("shop", (SHOP, "shop"), Some("clients"));
    given(&watching, &session(id(SHOP), at(5)), &shop);
    world.scan(&mut watching);
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let [before, after] = [1, 9].map(|minute| session(ids().unfiled, at(minute)));
    let placed = tier(given(&watching, &before, &shop));
    assert_eq!(placed, Tier::Standard, "{RULE}");
    assert_eq!(given(&watching, &after, &shop), moved("shop"), "{RULE}");
}

/// A checkout whose file takes another id waits for the project that it declared, whatever project its
/// sessions are filed under.
#[test]
fn a_checkout_that_takes_another_id_waits_for_the_project_that_it_declared() {
    let (world, shop, mut watching) = shop_of_clients("moves-id");
    world.declare("shop", (NEW, "mine"), None);
    world.scan(&mut watching);
    let under = [id(SHOP), id(NEW)].map(|project| session(project, at(1)));
    for facts in &under {
        let given = given(&watching, facts, &shop);
        assert_eq!(given, gone("clients/shop"), "{RULE}");
    }
    let shown = page(&watching);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].now, Now::Gone);
    let files: Vec<_> = (shown[0].files.iter())
        .map(|file| (file.project, file.path.as_deref()))
        .collect();
    assert_eq!(files, [(Some(id(NEW)), Some("mine"))]);
    let refused = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
    assert_eq!(code(refused), ErrorCode::CommandRefused);
    let answer = (watching.moves).confirm(command(2), sent(&shown[0], SaidOfMove::Gone));
    assert_eq!(answer.expect("the person's word").path, None);
    // Work goes on as of the project that the file names now. A session that was filed under the old one waits
    // until it ends (the module doc of `moves.rs`, What this does not hold).
    let [old, new] = &under;
    assert_eq!(tier(given(&watching, new, &shop)), Tier::Standard);
    assert_eq!(given(&watching, old, &shop), unknown(&shop));
}

/// Once the person says that a project is gone whose file was taken away, work in its checkout is placed as in
/// any folder, and the checkout is kept no more, until a project file stands there again.
#[test]
fn a_project_that_is_gone_lets_its_checkout_go() {
    let (world, shop, mut watching) = shop_of_clients("moves-gone");
    let of_shop = session(id(SHOP), at(1));
    std::fs::remove_file(kept::project_file(&shop)).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &shop), gone("clients/shop"));
    let shown = page(&watching);
    assert_eq!(shown[0].files[0].project, None, "{shown:?}");
    // Its folder is there, so nothing is said of a drive.
    let file = kept::project_file(&shop).display().to_string();
    assert_eq!(shown[0].files[0].file, file, "{RULE}");
    let answer = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Gone));
    answer.expect("the person's word");
    let later = session(ids().unfiled, at(9));
    for facts in [&of_shop, &later] {
        assert_eq!(tier(given(&watching, facts, &shop)), Tier::Standard);
    }
    world.scan(&mut watching);
    assert_eq!(world.kept(), Vec::<PathBuf>::new(), "{RULE}");
    drop(watching);
    let mut watching = world.start();
    assert_eq!(tier(given(&watching, &later, &shop)), Tier::Standard);

    // The first place on which the files agree is kept again.
    world.declare("shop", (SHOP, "shop"), Some("clients"));
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
    world.scan(&mut watching);
    assert_eq!(world.kept(), std::slice::from_ref(&shop));
    std::fs::remove_file(kept::project_file(&shop)).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &shop), gone("clients/shop"));
}

/// After a restart work of a project waits for the file of its checkout, whose drive is away. Once the person says
/// that the project is gone it waits elsewhere no more, and work in that checkout still does.
#[test]
fn a_project_on_a_drive_that_is_away_can_be_let_go() {
    let (world, shop, mut watching) = shop_of_clients("moves-away");
    let far = world.declare("drive/x/far", (NEW, "far"), None);
    let of_far = session(id(NEW), at(1));
    given(&watching, &of_far, &far);
    world.scan(&mut watching);
    drop(watching);
    let drive = world.home.folder().join("drive");
    std::fs::rename(&drive, world.home.folder().join("away")).expect("the drive goes");

    let (mut watching, lines) = world.start_on_disk();
    world.scan(&mut watching);
    let said = lines.taken();
    assert!(said.contains("1 kept checkouts cannot be read"), "{said}");
    for checkout in [&far, &shop] {
        let waits = placed(&watching, id(NEW), checkout);
        assert_eq!(waits, Some(unknown(&far)), "{RULE}");
        assert_eq!(given(&watching, &of_far, checkout), unknown(&far), "{RULE}");
    }
    let deep = session(ids().unfiled, at(9));
    let given_deep = given(&watching, &deep, &far.join("src").join("deep"));
    assert_eq!(given_deep, unknown(&far), "{RULE}");
    world.scan(&mut watching);
    let shown = page(&watching);
    // Nobody is to take it for gone by mistake.
    let file = kept::project_file(&far).display().to_string();
    let files: Vec<_> = shown[0].files.iter().map(|one| one.file.clone()).collect();
    assert_eq!(files, [format!("{file} {NO_ANSWER}")], "{RULE}");
    let answer = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Gone));
    answer.expect("the person's word");
    assert_eq!(given(&watching, &of_far, &far), unknown(&far), "{RULE}");
    let elsewhere = world.home.folder().to_owned();
    assert_eq!(tier(given(&watching, &of_far, &elsewhere)), Tier::Standard);
    world.scan(&mut watching);
    assert_eq!(world.kept(), [far, shop], "{RULE}");
}

/// The drive of a checkout goes while the daemon runs. The entry of its project says so beside the file from the next
/// scan on, as after a restart. A folder that is gone while the one above it stands gives no such words.
#[test]
fn a_drive_that_goes_while_the_daemon_runs_is_named_beside_the_file() {
    for (goes, is_named) in [("drive", true), ("drive/x/far", false)] {
        let (world, _, mut watching) = shop_of_clients("moves-goes");
        let far = world.declare("drive/x/far", (NEW, "far"), None);
        given(&watching, &session(id(NEW), at(1)), &far);
        world.scan(&mut watching);
        let goes = world.home.folder().join(goes);
        std::fs::rename(&goes, world.home.folder().join("away")).expect("it goes");
        world.scan(&mut watching);
        let [shown] = page(&watching).try_into().expect("one project waits");
        assert_eq!(shown.now, Now::Gone, "{RULE}");
        let file = kept::project_file(&far).display().to_string();
        let wanted = if is_named {
            format!("{file} {NO_ANSWER}")
        } else {
            file
        };
        let files: Vec<_> = shown.files.iter().map(|one| one.file.as_str()).collect();
        assert_eq!(files, [wanted.as_str()], "{RULE}");
        // What was shown is what is confirmed.
        let answer = (watching.moves).confirm(command(1), sent(&shown, SaidOfMove::Gone));
        answer.expect("the person's word");
    }
}

/// The files are read again before a word is taken, so what changed since it was shown is not confirmed, and
/// the scans still say that a file changed.
#[test]
fn a_file_that_changed_since_it_was_shown_is_not_confirmed() {
    let (world, shop, mut watching) = shop_of_clients("moves-changed");
    let of_shop = session(id(SHOP), at(1));
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let shown = page(&watching);
    world.declare("shop", (SHOP, "elsewhere"), None);
    let refused = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
    assert_eq!(code(refused), ErrorCode::CommandConflict, "{RULE}");
    assert_eq!(given(&watching, &of_shop, &shop), moved("elsewhere"));
    let said = world.scan(&mut watching).expect("a file changed");
    assert!(said.contains("the definition files changed"), "{said}");
    // The pins above it are part of what is shown as well.
    let shown = page(&watching);
    let clients = "[default]\ntier = \"fast\"\n";
    world.write("hive-home/projects/clients/router.toml", clients);
    let refused = (watching.moves).confirm(command(2), sent(&shown[0], SaidOfMove::Moved));
    assert_eq!(code(refused), ErrorCode::CommandConflict, "{RULE}");
}

/// Another checkout that declares the project at its place holds the pins for it alone (the module doc, What
/// this does not hold).
#[test]
fn a_checkout_beside_the_right_one_moves_nothing() {
    let (world, shop, mut watching) = shop_of_clients("moves-beside");
    let tree = world.declare("tree", (SHOP, "shop"), Some("clients"));
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(tier(given(&watching, &of_shop, &tree)), Tier::Fast);
    world.declare("tree", (SHOP, "shop"), None);
    world.scan(&mut watching);
    for checkout in [&shop, &tree] {
        assert_eq!(tier(given(&watching, &of_shop, checkout)), Tier::Fast);
    }
    assert_eq!(page(&watching), []);
    // The limit: one that has another id when Hive first reads it is another project.
    let copy = world.declare("copy", (NEW, "mine"), None);
    let of_new = session(id(NEW), at(1));
    assert_eq!(tier(given(&watching, &of_new, &copy)), Tier::Standard);
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
}

/// The file of one checkout takes another id, and a second one still gives the project its place: a worktree of it, a
/// clone, or the main checkout of the one that changed. New work in the changed one waits, and so it does in a worktree
/// that comes with the changed file, over a restart too. All work of the project itself goes on. The person is shown
/// where the new project stands and which pins end there, and their word lets the changed checkout go to it.
#[test]
fn a_checkout_that_takes_another_id_waits_while_another_one_keeps_the_project() {
    for (changed, other) in [("main", "tree"), ("main", "clone"), ("tree", "main")] {
        let case = format!("{changed} beside {other}: {RULE}");
        let (world, main, _) = worktree_of_clients("moves-left");
        for one in [changed, other] {
            world.declare(one, (SHOP, "shop"), Some("clients"));
        }
        let folder = |name: &str| FilesOnDisk.canonical(&world.home.folder().join(name));
        let [changed_at, other_at] = [changed, other].map(|one| folder(one).expect("a checkout"));
        let mut watching = world.start();
        for one in [&changed_at, &other_at] {
            watching.checkouts(None).below(&kept::tests::text(one));
        }
        world.scan(&mut watching);
        let [of_shop, of_new] = [SHOP, NEW].map(|project| session(id(project), at(1)));

        // The files say again what they said, and nobody needs to say anything.
        world.declare(changed, (NEW, "mine"), None);
        world.scan(&mut watching);
        assert_eq!(
            given(&watching, &of_new, &changed_at),
            moved("mine"),
            "{case}"
        );
        world.declare(changed, (SHOP, "shop"), Some("clients"));
        world.scan(&mut watching);
        assert_eq!(tier(given(&watching, &of_shop, &changed_at)), Tier::Fast);
        assert_eq!(page(&watching), [], "{case}");

        world.declare(changed, (NEW, "mine"), None);
        world.scan(&mut watching);
        let later = world.worktree_of(&main, "later", (NEW, "mine"), None);
        given(&watching, &of_new, &later);
        world.scan(&mut watching);
        for when in ["at first", "after a restart"] {
            for one in [&changed_at, &later] {
                let given = given(&watching, &of_new, one);
                assert_eq!(given, moved("mine"), "{when}, {}: {case}", one.display());
            }
            for one in [&other_at, &changed_at] {
                let given = tier(given(&watching, &of_shop, one));
                assert_eq!(given, Tier::Fast, "{when}, {}: {case}", one.display());
            }
            world.scan(&mut watching);
            drop(watching);
            watching = world.start();
        }

        let [shown] = page(&watching).try_into().expect("one project waits");
        assert_eq!(
            (shown.project, shown.kept.path.as_str()),
            (id(SHOP), "clients/shop")
        );
        let there = ProjectPlace {
            path: "mine".to_owned(),
            above: Vec::new(),
        };
        assert_eq!(shown.now, Now::Moved { place: there }, "{case}");
        let says = |project: u8| {
            let files = shown
                .files
                .iter()
                .filter(|file| file.project == Some(id(project)));
            files.count()
        };
        // Each of the three stands there with what it says, and beside a clone the worktree of the main checkout.
        assert_eq!((says(NEW), says(SHOP)), (2, 1), "{case}: {shown:?}");
        let refused = (watching.moves).confirm(command(1), sent(&shown, SaidOfMove::Gone));
        assert_eq!(code(refused), ErrorCode::CommandRefused, "{case}");
        let answer = (watching.moves).confirm(command(2), sent(&shown, SaidOfMove::Moved));
        let answer = answer.expect("the person's word");
        // The place that the home keeps of the project of the entry, which has not moved.
        assert_eq!(answer.path.as_deref(), Some("clients/shop"), "{case}");
        let said = world.scan(&mut watching).expect("it is said");
        assert!(said.contains("is of the project mine now"), "{said}");
        for when in ["at first", "after a restart"] {
            assert_eq!(page(&watching), [], "{when}: {case}");
            for one in [&changed_at, &later] {
                let given = tier(given(&watching, &of_new, one));
                assert_eq!(given, Tier::Standard, "{when}, {}: {case}", one.display());
            }
            assert_eq!(tier(given(&watching, &of_shop, &other_at)), Tier::Fast);
            world.scan(&mut watching);
            drop(watching);
            watching = world.start();
        }
    }
}

/// Two checkouts of one project take two other ids. The person is shown one place after the other, and a word is for
/// the project that was shown with it.
#[test]
fn a_word_lets_the_checkouts_go_to_the_project_that_was_shown_alone() {
    let (world, shop, mut watching) = shop_of_clients("moves-left-twice");
    let more = ["one", "two"].map(|one| world.declare(one, (SHOP, "shop"), Some("clients")));
    for one in &more {
        watching.checkouts(None).below(&kept::tests::text(one));
    }
    world.scan(&mut watching);
    world.declare("one", (NEW, "first"), None);
    world.declare("two", (NEW + 1, "second"), None);
    world.scan(&mut watching);
    let of = [NEW, NEW + 1].map(|project| session(id(project), at(1)));
    for (number, name) in [(1, "first"), (2, "second")] {
        for at in usize::from(number) - 1..2 {
            let name = ["first", "second"][at];
            assert_eq!(given(&watching, &of[at], &more[at]), moved(name), "{RULE}");
        }
        let [shown] = page(&watching).try_into().expect("one project waits");
        let answer = (watching.moves).confirm(command(number), sent(&shown, SaidOfMove::Moved));
        let answer = answer.expect("the person's word");
        assert_eq!(answer.path.as_deref(), Some("clients/shop"), "{RULE}");
        let said = world.scan(&mut watching).expect("it is said");
        let goes = format!("is of the project {name} now");
        assert!(said.contains(&goes), "{said}: {RULE}");
    }
    assert_eq!(page(&watching), [], "{RULE}");
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(
        tier(given(&watching, &of_shop, &shop)),
        Tier::Fast,
        "{RULE}"
    );
}

/// A session writes the id of a repository into its file that the daemon did not meet yet, and that repository comes
/// meanwhile, with a second clone later. Both are held while a checkout that declared the shop names that id, and no
/// longer: once the file is as it was nobody waits, over a restart too.
#[test]
fn a_repository_whose_id_a_session_borrowed_waits_no_longer_than_the_session_names_it() {
    for is_restarted in [false, true] {
        let case = format!("restarted: {is_restarted}: {RULE}");
        let (world, shop, mut watching) = shop_of_clients("moves-borrowed");
        let beside = world.declare("beside", (SHOP, "shop"), Some("clients"));
        watching.checkouts(None).below(&kept::tests::text(&beside));
        world.scan(&mut watching);
        world.declare("beside", (NEW, "mine"), None);
        world.scan(&mut watching);

        let of_office = session(id(NEW), at(1));
        let office = world.declare("office", (NEW, "office"), Some("clients"));
        let given_office = given(&watching, &of_office, &office);
        assert!(
            matches!(given_office, OfRoutes::Waits(Why::Moved { .. })),
            "{given_office:?}: {case}"
        );
        world.scan(&mut watching);
        assert_eq!(page(&watching).len(), 1, "{case}");

        world.declare("beside", (SHOP, "shop"), Some("clients"));
        world.scan(&mut watching);
        if is_restarted {
            drop(watching);
            watching = world.start();
            for one in [&beside, &office] {
                watching.checkouts(None).below(&kept::tests::text(one));
            }
        }
        let second = world.declare("second", (NEW, "office"), Some("clients"));
        for one in [&office, &second] {
            let given = given(&watching, &of_office, one);
            assert_eq!(tier(given), Tier::Fast, "{}: {case}", one.display());
        }
        assert_eq!(page(&watching), [], "{case}");
        let of_shop = session(id(SHOP), at(1));
        for one in [&shop, &beside] {
            assert_eq!(tier(given(&watching, &of_shop, one)), Tier::Fast, "{case}");
        }

        // It is known now, so the same edit holds nobody but the checkout in which it is made.
        world.scan(&mut watching);
        world.declare("beside", (NEW, "mine"), None);
        world.scan(&mut watching);
        for one in [&office, &second] {
            let given = given(&watching, &of_office, one);
            assert!(
                !matches!(given, OfRoutes::Waits(Why::Moved { .. })),
                "{given:?}: {case}"
            );
        }
    }
}

/// Two checkouts of a project name other ones, and the parent that the first of them names is declared by no file. The
/// person is shown the other one, whose place can be confirmed, and then what is to be mended.
#[test]
fn a_file_that_is_to_be_mended_holds_up_no_word_for_another_checkout() {
    let (world, _, mut watching) = shop_of_clients("moves-left-open");
    for one in ["aaa", "bbb"] {
        let checkout = world.declare(one, (SHOP, "shop"), Some("clients"));
        watching
            .checkouts(None)
            .below(&kept::tests::text(&checkout));
    }
    world.scan(&mut watching);
    world.declare("aaa", (NEW, "first"), Some("nobody"));
    let second = world.declare("bbb", (NEW + 1, "second"), Some("clients"));
    world.scan(&mut watching);
    let [shown] = page(&watching).try_into().expect("one project waits");
    let Now::Moved { place } = &shown.now else {
        panic!("it can be confirmed: {shown:?}: {RULE}");
    };
    assert_eq!(place.path, "clients/second", "{RULE}");
    let answer = (watching.moves).confirm(command(1), sent(&shown, SaidOfMove::Moved));
    answer.expect("the person's word");
    let of_second = session(id(NEW + 1), at(1));
    let given = given(&watching, &of_second, &second);
    assert_eq!(tier(given), Tier::Fast, "{RULE}");
    let [shown] = page(&watching).try_into().expect("one project waits");
    assert_eq!(shown.now, Now::Open, "{RULE}");
}

/// A project moves, and another checkout of it names a further project. The entry shows where the project stands now,
/// so the word is for that alone: the other checkout is the next entry, and waits until then.
#[test]
fn a_word_for_a_project_that_moved_lets_no_checkout_go_to_another_one() {
    let (world, shop, mut watching) = shop_of_clients("moves-both");
    let beside = world.declare("beside", (SHOP, "shop"), Some("clients"));
    watching.checkouts(None).below(&kept::tests::text(&beside));
    world.scan(&mut watching);
    world.declare("shop", (SHOP, "shop"), None);
    world.declare("beside", (NEW, "mine"), None);
    world.scan(&mut watching);
    let [of_shop, of_new] = [SHOP, NEW].map(|project| session(id(project), at(1)));
    for (number, now, then) in [(1, "shop", "shop"), (2, "mine", "shop")] {
        let given = given(&watching, &of_new, &beside);
        assert!(
            matches!(given, OfRoutes::Waits(Why::Moved { .. })),
            "{given:?}: {RULE}"
        );
        let [shown] = page(&watching).try_into().expect("one project waits");
        let Now::Moved { place } = &shown.now else {
            panic!("it can be confirmed: {shown:?}: {RULE}");
        };
        assert_eq!((shown.project, place.path.as_str()), (id(SHOP), now));
        let answer = (watching.moves).confirm(command(number), sent(&shown, SaidOfMove::Moved));
        let answer = answer.expect("the person's word");
        assert_eq!(answer.path.as_deref(), Some(then), "{RULE}");
    }
    assert_eq!(page(&watching), [], "{RULE}");
    for (facts, folder) in [(&of_shop, &shop), (&of_new, &beside)] {
        assert_eq!(
            tier(given(&watching, facts, folder)),
            Tier::Standard,
            "{RULE}"
        );
    }
}

/// The project to which the person lets a checkout go has its place from their word on, and not from the next scan, also
/// where the daemon ends before that.
#[test]
fn a_new_project_has_its_place_with_the_word_of_the_person() {
    for is_restarted in [false, true] {
        new_project_has_its_place(is_restarted);
    }
}

fn new_project_has_its_place(is_restarted: bool) {
    let (world, _, mut watching) = shop_of_clients("moves-left-again");
    let one = world.declare("one", (SHOP, "shop"), Some("clients"));
    watching.checkouts(None).below(&kept::tests::text(&one));
    world.scan(&mut watching);
    world.declare("one", (NEW, "mine"), None);
    world.scan(&mut watching);
    let [shown] = page(&watching).try_into().expect("one project waits");
    let answer = (watching.moves).confirm(command(1), sent(&shown, SaidOfMove::Moved));
    answer.expect("the person's word");
    if is_restarted {
        drop(watching);
        world.declare("one", (NEW, "mine"), Some("clients"));
        watching = world.start();
        watching.checkouts(None).below(&kept::tests::text(&one));
    } else {
        world.declare("one", (NEW, "mine"), Some("clients"));
        world.scan(&mut watching);
    }
    let [shown] = page(&watching).try_into().expect("one project waits");
    assert_eq!(shown.kept.path, "mine", "restarted: {is_restarted}: {RULE}");
}

/// A checkout takes the id of a project that is known. One that comes with that project later is of it, and waits for
/// nothing that the first one declared.
#[test]
fn a_checkout_of_a_known_project_is_not_held_by_one_that_took_its_id() {
    let (world, _, mut watching) = shop_of_clients("moves-left-known");
    let declares = |at: &str, project| world.declare(at, project, Some("clients"));
    let (shop, office) = ((SHOP, "shop"), (NEW, "office"));
    let one = declares("one", shop);
    for checkout in [&one, &declares("office", office)] {
        watching.checkouts(None).below(&kept::tests::text(checkout));
    }
    world.scan(&mut watching);
    declares("one", office);
    world.scan(&mut watching);
    let of_office = session(id(NEW), at(1));
    let later = declares("later", office);
    let given_later = given(&watching, &of_office, &later);
    assert_eq!(tier(given_later), Tier::Fast, "{RULE}");
    let given_one = given(&watching, &of_office, &one);
    assert_eq!(given_one, moved("clients/office"), "{RULE}");
}

/// Each worker and each launch asks for the places, and the file is written as long as the disk takes. So nobody waits
/// for a write who asks for them. A project that gets its first place meanwhile, and that another scan finds elsewhere
/// before the word is written, has it still.
#[test]
fn a_write_of_the_file_holds_up_nobody_who_asks_for_the_places() {
    let (world, _, watching) = shop_of_clients("moves-writing");
    let office = world.declare("office", (NEW, "office"), Some("clients"));
    let home = world.home.folder().to_owned();
    let of_nobody = format!("id = \"{}\"\nname = \"office\"\n", id(NEW));
    let (moves, comes) = (watching.moves.clone(), Arc::new(AtomicBool::new(false)));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let stands = {
        let (comes, asked) = (Arc::clone(&comes), Arc::clone(&asked));
        move || {
            let is_free = moves.held.try_lock().is_ok();
            asked.lock().expect("the answers").push(is_free);
            if is_free && comes.swap(false, Ordering::SeqCst) {
                Registry::add_repository_shared(&moves.registry, &office, &FilesOnDisk);
                moves.see(&moves.current());
                let file = home.join("office").join(".hive").join("project.toml");
                std::fs::write(file, &of_nobody).expect("the file of the office");
                assert!(moves.scan(moves.files.as_ref()).0.is_some(), "it changed");
            }
            true
        }
    };
    let mut watching = watching.while_stands(Arc::new(stands));
    let is_free = |when: &str| {
        let asked = std::mem::take(&mut *asked.lock().expect("the answers"));
        assert!(!asked.is_empty(), "{when} the file is written: {RULE}");
        assert!(asked.iter().all(|one| *one), "{when}: {asked:?}: {RULE}");
    };
    world.declare("shop", (SHOP, "shop"), None);
    world.declare("later", (NEW + 1, "later"), None);
    let _ = (watching.checkouts(None)).below(&kept::tests::text(&folder(&world, "later")));
    world.scan(&mut watching);
    is_free("with a scan");
    let [shown] = page(&watching).try_into().expect("one project waits");
    comes.store(true, Ordering::SeqCst);
    let answer = (watching.moves).confirm(command(1), sent(&shown, SaidOfMove::Moved));
    answer.expect("the person's word");
    is_free("with a word");
    let [shown] = page(&watching).try_into().expect("the office waits");
    assert_eq!(shown.kept.path, "clients/office", "{RULE}");
}

/// The disk, on which something happens each time that the files of the home are listed.
struct Meanwhile {
    home: PathBuf,
    happens: Mutex<Box<dyn FnMut() + Send>>,
}

impl Files for Meanwhile {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let items = FilesOnDisk.items(folder);
        if folder == self.home {
            (self.happens.lock().expect("what happens"))();
        }
        items
    }
    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        FilesOnDisk.stamp(file)
    }
    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        FilesOnDisk.read(file)
    }
    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        FilesOnDisk.canonical(path)
    }
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        FilesOnDisk.entries(folder)
    }
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        FilesOnDisk.standing(path)
    }
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        FilesOnDisk.read_here(file)
    }
}

/// A checkout comes while the files are read for a word of the person, so the registry drops that reading. They are read
/// again: a file that changed since it was shown is seen, and where a checkout comes each time nothing is confirmed.
#[test]
fn a_word_is_held_against_files_that_were_read_to_the_end() {
    for (comes, wanted) in [(1, SHOWN_ANOTHER), (usize::MAX, NOT_READ)] {
        let (world, shop, mut watching) = shop_of_clients("moves-overtaken");
        world.declare("shop", (SHOP, "shop"), None);
        world.scan(&mut watching);
        let shown = page(&watching);
        if comes == 1 {
            world.declare("shop", (SHOP, "elsewhere"), None);
        }
        let more = world.home.folder().join("more");
        let registry = Arc::clone(&watching.registry);
        let mut come = 0;
        let happens = move || {
            if come < comes {
                come += 1;
                let checkout = more.join(come.to_string());
                std::fs::create_dir_all(checkout.join(".hive")).expect("a checkout comes");
                let checkout = FilesOnDisk.canonical(&checkout).expect("the checkout");
                Registry::add_repository_shared(&registry, &checkout, &FilesOnDisk);
            }
        };
        let home = Root::Home(world.hive()).folder();
        watching.moves.files = Arc::new(Meanwhile {
            home,
            happens: Mutex::new(Box::new(happens)),
        });
        let before = watching.moves.see(&watching.current());
        let refused = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
        let refused = refused.expect_err(RULE);
        assert_eq!(
            (refused.error, refused.message.as_str()),
            (ErrorCode::CommandConflict, wanted)
        );
        assert!(
            watching.registry().repositories().len() > 1,
            "a checkout came"
        );
        let after = watching.moves.see(&watching.current());
        assert_eq!(before.stood, after.stood, "nothing is confirmed: {RULE}");
        let of_shop = session(id(SHOP), at(1));
        let given = given(&watching, &of_shop, &shop);
        assert!(
            matches!(given, OfRoutes::Waits(Why::Moved { .. })),
            "{given:?}"
        );
    }
}

/// A scan and the reading for a word go one after the other: while the files of the home are listed for either, no
/// other one begins.
#[test]
fn one_scan_runs_at_a_time() {
    let (world, _, mut watching) = shop_of_clients("moves-alone");
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let shown = page(&watching);
    let alone = Arc::new(Mutex::new(Vec::new()));
    let scanning = Arc::clone(&watching.moves.scanning);
    let sees = Arc::clone(&alone);
    watching.moves.files = Arc::new(Meanwhile {
        home: Root::Home(world.hive()).folder(),
        happens: Mutex::new(Box::new(move || {
            let another = scanning.try_lock();
            sees.lock().expect("what was seen").push(another.is_err());
        })),
    });
    let seen = || std::mem::take(&mut *alone.lock().expect("what was seen"));
    world.scan(&mut watching);
    let of_scan = seen();
    let answer = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
    answer.expect("the person's word");
    for seen in [of_scan, seen()] {
        assert!(!seen.is_empty(), "the files were listed");
        assert!(seen.iter().all(|alone| *alone), "{seen:?}: {RULE}");
    }
}

/// Makes `path` in the folder of a test, and gives it as the system resolves it.
fn folder(world: &World, path: &str) -> PathBuf {
    let folder = world.home.folder().join(path);
    std::fs::create_dir_all(&folder).expect("a folder");
    hive_registry::file::Disk
        .canonical(&folder)
        .expect("a folder")
}

/// A session is held by the checkout that holds its folder, however deep it lies there, over a restart too. So
/// is one that is filed under what the file says now. A folder beside the checkout is none of it.
#[test]
fn a_session_deep_in_a_checkout_waits_for_the_project_that_the_checkout_declared() {
    let (world, _, mut watching) = shop_of_clients("moves-deep");
    let deep = folder(&world, "shop/src/deep");
    let beside = folder(&world, "shop-beside");
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(tier(given(&watching, &of_shop, &deep)), Tier::Fast);
    world.declare("shop", (NEW, "mine"), None);
    world.scan(&mut watching);
    let of_new = session(id(NEW), at(1));
    let judged = |watching: &Watching| {
        assert_eq!(
            given(watching, &of_new, &deep),
            gone("clients/shop"),
            "{RULE}"
        );
        assert_eq!(
            given(watching, &of_shop, &deep),
            gone("clients/shop"),
            "{RULE}"
        );
        assert_eq!(tier(given(watching, &of_new, &beside)), Tier::Standard);
    };
    judged(&watching);
    drop(watching);
    judged(&world.start());
}

/// A checkout that comes below the one of a session while it runs is none of its own: the session stays with the
/// routes of its checkout, and with the wait of one whose file is broken.
#[test]
fn a_checkout_that_comes_below_the_one_of_a_session_takes_nothing_from_it() {
    let (world, _, watching) = shop_of_clients("moves-below");
    let of_shop = session(id(SHOP), at(1));
    let routes = |checkout: &str, tier: &str| {
        let text = format!("[default]\ntier = \"{tier}\"\n");
        world.write(&format!("{checkout}/.hive/router.toml"), &text);
    };
    // The first checkout of the snapshot would place a session that has none of its own.
    routes("shop", "fast");
    world.declare("tree", (SHOP, "shop"), Some("clients"));
    routes("tree", "deep");
    let sub = folder(&world, "tree/sub");
    drop(watching);
    let watching = world.start();
    assert_eq!(tier(given(&watching, &of_shop, &sub)), Tier::Deep, "{RULE}");
    world.declare("tree/sub", (NEW, "mine"), None);
    assert_eq!(tier(given(&watching, &of_shop, &sub)), Tier::Deep, "{RULE}");

    let broken = world.write("broken/.hive/project.toml", "id = \n");
    let sub = folder(&world, "broken/sub");
    let broken = broken.ancestors().nth(2).expect("the checkout");
    let broken = hive_registry::file::Disk
        .canonical(broken)
        .expect("the checkout");
    let filed_nowhere = session(ids().unfiled, world.clock.now());
    assert_eq!(given(&watching, &filed_nowhere, &sub), unknown(&broken));
    world.declare("broken/sub", (6, "other"), None);
    let given = given(&watching, &filed_nowhere, &sub);
    assert_eq!(given, unknown(&broken), "{RULE}");
}

/// The home may name a folder of a checkout for another project. Its work there is that project's, and waits for
/// nothing that the file of the checkout says.
#[test]
fn a_folder_that_the_home_names_for_another_project_waits_for_none_that_moved_around_it() {
    let (world, shop, watching) = shop_of_clients("moves-named");
    let side = folder(&world, "shop/side");
    let text = format!(
        "id = \"{}\"\n\n[[workspace]]\npath = '{}'\n",
        id(NEW),
        side.display()
    );
    world.write("hive-home/projects/side/project.toml", &text);
    world.write(
        "hive-home/projects/side/router.toml",
        "[default]\ntier = \"bulk\"\n",
    );
    drop(watching);
    let mut watching = world.start();
    let (of_side, of_shop) = (session(id(NEW), at(1)), session(id(SHOP), at(1)));
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &shop), moved("shop"));
    assert_eq!(given(&watching, &of_shop, &side), moved("shop"), "{RULE}");
    assert_eq!(
        tier(given(&watching, &of_side, &side)),
        Tier::Bulk,
        "{RULE}"
    );
}

/// Once the person let a project go whose file was taken out of a folder below another checkout, work there is
/// that checkout's.
#[test]
fn a_folder_that_was_let_go_belongs_to_the_checkout_above_it() {
    let (world, _, watching) = shop_of_clients("moves-above");
    let sub = world.declare("shop/sub", (NEW, "sub"), None);
    let of_shop = session(id(SHOP), at(9));
    given(&watching, &session(id(NEW), at(1)), &sub);
    let mut watching = watching;
    world.scan(&mut watching);
    std::fs::remove_file(kept::project_file(&sub)).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &sub), gone("sub"), "{RULE}");
    let shown = page(&watching);
    let answer = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Gone));
    answer.expect("the person's word");
    assert_eq!(tier(given(&watching, &of_shop, &sub)), Tier::Fast, "{RULE}");
}

/// Nothing is confirmed that the home does not keep, nor before it says what it kept.
#[test]
fn a_word_that_the_home_does_not_keep_is_not_taken() {
    let (world, shop, mut watching) = shop_of_clients("moves-unkept");
    let of_shop = session(id(SHOP), at(1));
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let shown = page(&watching);
    let beside = world.file().with_extension("json.new");
    std::fs::create_dir_all(beside.join("held")).expect("a folder");
    let confirms = sent(&shown[0], SaidOfMove::Moved);
    let refused = watching.moves.confirm(command(1), confirms.clone());
    assert_eq!(code(refused), ErrorCode::Internal, "{RULE}");
    assert_eq!(given(&watching, &of_shop, &shop), moved("shop"), "{RULE}");
    std::fs::remove_dir_all(&beside).expect("the folder goes");
    watching.moves.unread.store(true, Ordering::SeqCst);
    let refused = watching.moves.confirm(command(1), confirms.clone());
    assert_eq!(code(refused), ErrorCode::Internal, "{RULE}");
    watching.moves.unread.store(false, Ordering::SeqCst);
    let answer = watching.moves.confirm(command(1), confirms);
    assert_eq!(
        answer.expect("the person's word").path.as_deref(),
        Some("shop")
    );
}

/// A home that went, or in whose place another one stands, is not the daemon's to write into. So the word of the
/// person is refused, and the file there stays as it is.
#[test]
fn a_word_is_not_written_into_the_home_of_another_daemon() {
    let (world, shop, mut watching) = shop_of_clients("moves-of-another");
    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    let shown = page(&watching);
    let of_another = r#"{"version":1,"checkouts":[]}"#;
    std::fs::write(world.file(), of_another).expect("the file of another home");
    let watching = watching.while_stands(Arc::new(|| false));
    let refused = (watching.moves).confirm(command(1), sent(&shown[0], SaidOfMove::Moved));
    assert_eq!(code(refused), ErrorCode::Internal, "{RULE}");
    let text = std::fs::read_to_string(world.file()).expect("the file");
    assert_eq!(text, of_another, "{RULE}");
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(given(&watching, &of_shop, &shop), moved("shop"), "{RULE}");
}

/// The last hundred answers are kept. A command whose answer fell out is judged by its hash and moves nothing.
#[test]
fn a_command_whose_answer_fell_out_moves_nothing_twice() {
    let (world, shop, mut watching) = shop_of_clients("moves-many");
    let mut first = None;
    for number in 0..=u16::try_from(ANSWERS_MOST).expect("a number") {
        let parent = (number % 2 == 1).then_some("clients");
        world.declare("shop", (SHOP, "shop"), parent);
        world.scan(&mut watching);
        let shown = page(&watching);
        let confirms = sent(&shown[0], SaidOfMove::Moved);
        (watching.moves.confirm(command(number), confirms.clone())).expect("the person's word");
        first.get_or_insert(confirms);
    }
    let first = first.expect("a command");
    let of_shop = session(id(SHOP), at(1));
    let before = given(&watching, &of_shop, &shop);
    let refused = watching.moves.confirm(command(0), first);
    assert_eq!(code(refused), ErrorCode::CommandConflict, "{RULE}");
    assert_eq!(given(&watching, &of_shop, &shop), before);
    world.scan(&mut watching);
    let watching = world.start();
    assert_eq!(watching.moves.held().answers.len(), ANSWERS_MOST);
    assert_eq!(given(&watching, &of_shop, &shop), before);
}

/// A project below one that is renamed stands where it stood, and is named by its path of now.
#[test]
fn a_project_that_is_renamed_did_not_move() {
    let (world, shop, mut watching) = shop_of_clients("moves-renamed");
    world.declare("shop", (SHOP, "store"), Some("clients"));
    world.scan(&mut watching);
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
    std::fs::remove_file(kept::project_file(&shop)).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &shop), gone("clients/store"));
}

/// Without the setting steer the socket asks of no confirmation whose it is, so the routes do not stand.
#[test]
fn the_routes_stand_with_the_setting_steer_alone() {
    assert!(MovesServe.stands(true));
    assert!(!MovesServe.stands(false), "{RULE}");
}

/// The names of a checkout go on along the links of the person to where the last one leads, also by notes of different times,
/// and each is named once where two of them lead to each other. It is held to the project of the last one that declared one.
#[test]
fn the_names_of_a_checkout_end_where_the_last_link_leads() {
    let [shop, till, zoo] = ["shop", "till", "zoo"].map(Path::new);
    for (led, declared, names, held) in [
        (
            vec![],
            vec![(shop, SHOP), (till, CLIENTS)],
            vec![shop],
            SHOP,
        ),
        (
            vec![(shop, till)],
            vec![(shop, SHOP), (till, CLIENTS)],
            vec![shop, till],
            CLIENTS,
        ),
        (
            vec![(shop, till)],
            vec![(shop, SHOP)],
            vec![shop, till],
            SHOP,
        ),
        (
            vec![(shop, till), (till, zoo)],
            vec![(shop, SHOP), (till, SHOP), (zoo, CLIENTS)],
            vec![shop, till, zoo],
            CLIENTS,
        ),
        (
            vec![(shop, till), (till, shop)],
            vec![(shop, SHOP), (till, CLIENTS)],
            vec![shop, till],
            CLIENTS,
        ),
    ] {
        let of = |(one, to): (&Path, &Path)| (one.to_owned(), to.to_owned());
        let places = Places {
            led: led.into_iter().map(of).collect(),
            declared: (declared.into_iter())
                .map(|(one, project)| (one.to_owned(), id(project)))
                .collect(),
            ..Places::default()
        };
        assert_eq!(places.names(shop), names, "{RULE}");
        assert_eq!(
            places.declared_by(shop),
            Some(id(held)),
            "{names:?}: {RULE}"
        );
    }
}
