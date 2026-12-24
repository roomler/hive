use hive_core::placement::Tier;
use hive_router::rules::stood::Now as At;
use hive_router::rules::ways::Why;
use hive_router::shadow::writer::OfRoutes;

use super::super::Watching;
use super::super::kept::tests::{
    CLIENTS, SHOP, World, at, given, gone, id, ids, session, tier, unknown,
};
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

    let confirms = sent(shown, SaidOfMove::Moved);
    let answer = (watching.moves.confirm(command(3), confirms.clone())).expect("the person's word");
    assert_eq!(answer.path.as_deref(), Some("shop"));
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
    // The limit: under another id it is another project.
    world.declare("tree", (NEW, "mine"), None);
    world.scan(&mut watching);
    let of_new = session(id(NEW), at(1));
    assert_eq!(tier(given(&watching, &of_new, &tree)), Tier::Standard);
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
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
