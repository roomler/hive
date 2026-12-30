//! The files with the checkout of a launch (`defined/tried.rs`), held against what the first hook of a session in the
//! same folder makes of the files of the daemon.

use hive_store::projections::tree::places::Place;

use super::*;
use crate::daemon::defined::Tried;
use crate::daemon::defined::kept::tests::keeps;
use crate::daemon::placing::files::Grounds;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/defined/tried.rs";

/// All that the files of a launch hold, as [`state`] has it of the two registries.
type Of = (BTreeSet<Root>, String, String);

/// What the files of the launch hold.
fn of_the_launch(tried: &Tried) -> Of {
    let of = &tried.grounds;
    let snapshot = lock(&of.registry).current();
    (
        snapshot.roots().iter().cloned().collect(),
        said_by(&snapshot),
        format!("{:?}", of.holds.since),
    )
}

/// What the daemon of `case` holds that goes by the disk, or by the picture.
fn of_the_daemon(case: &Case, by_the_disk: bool) -> Of {
    let one = usize::from(!by_the_disk);
    (
        case.roots()[one].clone(),
        case.files()[one].clone(),
        case.noted()[one].clone(),
    )
}

/// Where the projects stand by `holds` once somebody asks with the files of `snapshot`.
fn stood(holds: &Holds, snapshot: &Arc<Snapshot>) -> String {
    format!("{:?}", holds.moves.see(snapshot))
}

/// Where work in `folder` runs, as a launch and as a call there have it.
fn place_of(case: &Case, folder: &Folder) -> Option<Place> {
    let there = case.node.resolve(folder);
    let folder = there.resolved?;
    Some(Place {
        node: ids().node,
        key: Spelling::of(System::MacOs, &folder).key().to_owned(),
        workspace: folder.workspace(ids().node),
        folder,
        resolved: true,
        checkout: there.checkout,
        repository: there.repository,
    })
}

/// Which files hold the work in `place` by `grounds`, with all that they say.
fn holds_there(grounds: &dyn Grounds, place: Option<&Place>) -> String {
    let stands = grounds.stands(place);
    let of = (&stands.own, &stands.roots, &stands.mains, stands.alone);
    format!("{of:?} {} {}", stands.is_nowhere, said_by(&stands.snapshot))
}

/// How many launches were tried on nodes of dice, and what became of them.
#[derive(Default, Debug)]
struct Count {
    new: usize,
    known: usize,
    waits: usize,
    links: usize,
}

/// Holds one node of dice: what a launch would go by is what the daemon holds once a session started there, and
/// trying it changes nothing.
fn one_node(number: u64, count: &mut Count) {
    let mut dice = Dice(number);
    let node = Node::default();
    node.writes("/w/a", "a");
    for _ in 0..3 + dice.below(8) {
        changes(&node, &mut dice);
    }
    let fails = dice.below(4) == 0;
    let mut case = Case::new(node);
    for step in 0..6 {
        let told = |what: &str| format!("node {number}, step {step}, {what}: {RULES}");
        if dice.below(3) == 0 {
            changes(&case.node, &mut dice);
            case.scan();
            case.scan();
        }
        if fails {
            let errors = [Does::Errs, Does::Fails(io::ErrorKind::PermissionDenied)];
            case.node.turns(Some(Turn {
                after: 0,
                most: None,
                folders: vec![dice.one(SPOTS).into()],
                does: dice.one(&errors),
            }));
        }
        is_at_rest(&case.picture);
        case.passes_by(LATELY + Duration::from_secs(1));
        for scan in &case.scans {
            scan.once.again(|_| ());
        }
        let of = Reported::by_a_hook(session(&mut dice).folder().clone());
        let since = case.later();
        let holds = case.scans[1].holds();
        let all = || {
            let away = lock(&holds.remembered).clone();
            let (places, known) = (holds.moves.places(), &case.scans[1].known);
            let added = case.scans[1].added.load(Ordering::SeqCst);
            format!("{:?} {places:?} {away:?} {known:?} {added}", state(&case))
        };
        let before = all();
        let place = place_of(&case, of.folder());
        let tried = case.by_picture.tried(&of);
        // Whoever goes by the files asks which of them hold the work, and where the projects stand.
        let by_the_launch = tried.as_ref().ok().and_then(|tried| {
            let grounds = &*tried.as_ref()?.grounds;
            let there = holds_there(grounds, place.as_ref());
            let snapshot = lock(&grounds.registry).current();
            Some((there, stood(&grounds.holds, &snapshot)))
        });
        let after = all();
        assert_eq!(after, before, "{} {of:?}", told("trying changes nothing"));
        let before = of_the_daemon(&case, false);
        // The daemon takes it up behind the launch, or a session starts there.
        let is_taken_up = dice.below(2) == 0;
        let known = match &tried {
            Ok(Some(tried)) if is_taken_up => tried.is_taken_up(&*case.by_picture),
            _ => case.looked(&of, since).map(drop),
        };
        let tried = match (tried, known) {
            (Ok(tried), Ok(())) => tried,
            (Err(_), Err(_)) => {
                count.waits += 1;
                continue;
            }
            (tried, known) => panic!(
                "{} {of:?}: {tried:?}, {known:?}",
                told("one of the two waits")
            ),
        };
        let _ = case.by_disk.below(of.folder());
        let own = of_the_daemon(&case, false);
        assert_eq!(
            own,
            of_the_daemon(&case, true),
            "{} {of:?}",
            told("as by the disk")
        );
        let Some(tried) = tried else {
            count.known += 1;
            assert_eq!(own, before, "{} {of:?}", told("the daemon had it all"));
            continue;
        };
        count.new += 1;
        count.links += usize::from(of.folder().as_str().starts_with("/w/l"));
        let there = holds_there(&case.scans[1].of_places(None), place.as_ref());
        let of_a_session = (there, stood(&holds, &case.scans[1].current()));
        assert_eq!(
            by_the_launch,
            Some(of_a_session),
            "{} {of:?}",
            told("which files hold the launch, and where the projects stand")
        );
        assert_eq!(
            of_the_launch(&tried),
            of_the_daemon(&case, false),
            "{} {of:?}",
            told("the launch goes by it")
        );
    }
}

/// A launch is tried in folders of nodes that dice laid out, with links, worktrees, files that do not read and errors
/// of the disk. The files by which it goes are those of the daemon once a session started there, by the picture as by
/// the disk, and the daemon has the same once it takes the checkout up behind the launch. Where a hook waits, the
/// launch does.
#[test]
fn a_launch_goes_by_the_files_that_the_first_hook_of_a_session_would_have_read() {
    let nodes = std::env::var("HIVE_DICE_NODES")
        .ok()
        .and_then(|nodes| nodes.parse().ok())
        .unwrap_or(200);
    let mut count = Count::default();
    for number in 0..nodes {
        one_node(number, &mut count);
    }
    let least = |of_ten: u64| usize::try_from(nodes * of_ten / 10).expect("a small number");
    assert!(
        count.new > least(5) && count.known > least(5) && count.waits > least(1),
        "{count:?}: {RULES}"
    );
    assert!(count.links > 0, "{count:?}: {RULES}");
}

/// The disk hangs from each question on that the look before a launch asks, or gives up. The launch waits then, and
/// nothing of the checkout is the daemon's. Once the disk answers, it is tried as it would have been.
#[test]
fn a_launch_waits_where_the_disk_hangs_at_any_question() {
    let expected = {
        let case = Case::new(shop());
        let tried = case.by_picture.tried(&hook(TREE)).expect("it is known");
        of_the_launch(&tried.expect("a checkout that is new"))
    };
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let mut waits = 0;
        for after in 0.. {
            let told = format!("{does:?} after {after} questions: {RULES}");
            let case = Case::new(shop());
            let before = state(&case);
            case.node.turns(Some(Turn {
                after,
                most: None,
                folders: vec!["/w".into()],
                does,
            }));
            let tried = case.by_picture.tried(&hook(TREE));
            assert_eq!(state(&case), before, "{told}");
            let is_over = {
                let turn = lock(&case.node.turn);
                turn.as_ref().is_some_and(|turn| turn.after > 0)
            };
            if tried.is_err() {
                waits += 1;
                case.node.turns(None);
                is_at_rest(&case.picture);
                case.passes_by(AGAIN + Duration::from_secs(1));
                let tried = (0..3).find_map(|_| {
                    case.picture.asks_again();
                    is_at_rest(&case.picture);
                    case.by_picture.tried(&hook(TREE)).ok()
                });
                let tried = tried.flatten().unwrap_or_else(|| panic!("{told}"));
                assert_eq!(of_the_launch(&tried).0, expected.0, "{told}");
                assert_eq!(of_the_launch(&tried).1, expected.1, "{told}");
            } else if is_over {
                break;
            }
        }
        assert!(waits > 30, "{does:?}: {waits}: {RULES}");
    }
}

/// The files of the daemon changed since the look began, so the checkouts that it found are not added to them, and it
/// is made anew.
#[test]
fn a_launch_is_tried_over_the_files_that_its_look_saw() {
    let case = Case::new(shop());
    let adds = case.scans[1].adds(None);
    let before = case.scans[1].current();
    assert!(adds.apart(&before).is_some(), "the premise: {RULES}");
    let other = case.looked(&hook(LAB), case.later());
    assert!(other.expect("it is known").is_some(), "the premise");
    assert!(adds.apart(&before).is_none(), "{RULES}");
    assert!(adds.apart(&case.scans[1].current()).is_some(), "{RULES}");
}

/// Between the look and the log a session starts in another checkout, and the files of the daemon are others then.
/// The checkout of the launch is taken up beside it. So it is where a session started in the same one.
#[test]
fn a_checkout_is_taken_up_beside_what_came_since_the_look() {
    for beside in [LAB, TREE] {
        let case = Case::new(shop());
        let tried = case.by_picture.tried(&hook(TREE)).expect("it is known");
        let tried = tried.expect("a checkout that is new");
        let other = case.looked(&hook(beside), case.later());
        assert!(other.expect("it is known").is_some(), "the premise");
        tried.is_taken_up(&*case.by_picture).expect(RULES);
        let _ = case.by_disk.below(hook(beside).folder());
        let _ = case.by_disk.below(hook(TREE).folder());
        let [disk, picture] = case.roots();
        assert_eq!(picture, disk, "{beside}: {RULES}");
        let [disk, picture] = case.files();
        assert_eq!(picture, disk, "{beside}: {RULES}");
    }
}

/// The home keeps a checkout from before the last start, which has no project file any more, and the registry does
/// not have it yet. It stays one that is kept where a launch is tried there, and is none once the launch or a session
/// is there.
#[test]
fn a_kept_checkout_stays_kept_where_a_launch_is_tried_there() {
    let node = shop();
    node.writes("/k/old/api/a", "a");
    let case = Case::new(node);
    for scan in &case.scans {
        keeps(&scan.remembered, &folder("/k/old"));
    }
    let kept = || format!("{:?}", lock(&case.scans[1].remembered));
    let before = (kept(), state(&case));
    let tried = case.by_picture.tried(&hook("/k/old/api"));
    let tried = tried
        .expect("it is known")
        .expect("a checkout is kept there");
    assert!(before.0.contains("old"), "the premise: {}", before.0);
    assert_eq!((kept(), state(&case)), before, "{RULES}");
    tried.is_taken_up(&*case.by_picture).expect(RULES);
    let _ = case.by_disk.below(hook("/k/old/api").folder());
    assert_ne!(kept(), before.0, "{RULES}");
    assert_eq!(of_the_daemon(&case, false), of_the_daemon(&case, true));
}

/// A folder in no checkout, one that is not there and one whose checkouts the daemon has need no other files.
#[test]
fn a_folder_that_brings_nothing_new_has_no_files_of_its_own() {
    let case = Case::new(shop());
    let tries = |path: &str| {
        let tried = case.by_picture.tried(&hook(path)).expect("it is known");
        tried.is_some()
    };
    assert!(tries(TREE), "the premise: {RULES}");
    for path in ["/v", "/x/gone"] {
        assert!(!tries(path), "{path}: {RULES}");
    }
    is_filed(&case, TREE, "a session starts there");
    for path in [TREE, "/w/tree"] {
        assert!(!tries(path), "{path}: {RULES}");
    }
    assert!(tries(LAB), "another one is new: {RULES}");
}
