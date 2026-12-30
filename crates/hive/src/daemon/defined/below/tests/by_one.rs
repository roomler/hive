//! What the dice do not play (`a_session_is_filed_as_by_the_disk`), one after another.

use super::*;
use crate::daemon::defined::kept::tests::keeps;

/// Both daemons keep `checkout` from before they started, and their registries do not have it yet.
fn both_keep(case: &Case, checkout: &str) {
    for scan in &case.scans {
        keeps(&scan.remembered, &folder(checkout));
    }
}

/// The worktree of the shop goes with its folder, and is made anew at once by the project file `text`.
fn is_made_anew(case: &mut Case, text: &str) {
    case.node.removes("/w/tree");
    case.scan();
    case.node.worktree("/w/shop", "/w/tree");
    case.node.writes("/w/tree/.hive/project.toml", text);
}

/// Holds that the two daemons file a session in `path` alike and note the same of its checkout.
fn is_filed_alike(case: &Case, path: &str, told: &str) -> Option<ProjectId> {
    let of = hook(path);
    let given = case.looked(&of, case.later());
    let given = given.unwrap_or_else(|not| panic!("{told}: {path} waits for {not:?}: {RULES}"));
    let by_disk = case.by_disk.below(of.folder());
    let [own, disk] = [&given, &by_disk].map(|below| filed(below.as_ref(), &[path])[0]);
    assert_eq!(own, disk, "{told}: {RULES}");
    let [disk, picture] = case.roots();
    assert_eq!(picture, disk, "{told}: {RULES}");
    let [disk, picture] = case.noted();
    assert_eq!(picture, disk, "{told}: {RULES}");
    own
}

/// The home keeps a checkout from before the start, and learns so once somebody asked for a folder in it. The search asks for more
/// from then on than what it met. So it is made again, and the checkout is a root as by the disk.
#[test]
fn a_kept_checkout_counts_from_the_moment_on_at_which_it_is_known() {
    let node = shop();
    node.writes("/k/old/api/a", "a");
    let case = Case::new(node);
    let of = hook("/k/old/api");
    let given = case.looked(&of, case.later());
    assert!(given.is_ok_and(|given| given.is_none()), "{RULES}");
    let before = case.roots()[1].clone();
    both_keep(&case, "/k/old");
    let given = case.by_picture.known_below(&of, None);
    assert!(given.is_err(), "nobody asked for that one: {RULES}");
    is_at_rest(&case.picture);
    let given = case.by_picture.known_below(&of, None);
    assert!(given.is_ok(), "the search was made again: {RULES}");
    let _ = case.by_disk.below(of.folder());
    let [disk, picture] = case.roots();
    assert_eq!(picture, disk, "{RULES}");
    assert_ne!(picture, before, "the premise");
}

/// A checkout goes with its folder and is back, again and again. Its session waits for a scan each time, and not for the one that
/// read it when it was back before, also where nobody asked for it in between.
#[test]
fn a_checkout_that_goes_again_is_read_again() {
    let last = 4 + u8::try_from(SCANS).expect("a few");
    for is_asked_between in [true, false] {
        let mut case = Case::new(shop());
        is_filed(&case, "/w/tree", "before");
        for project in 4..=last {
            let text = format!("id = \"{}\"\nname = \"p{project}\"\n", id(project));
            is_made_anew(&mut case, &text);
            let given = case.looked(&hook("/w/tree"), case.later());
            assert!(given.is_err(), "{project}: nobody read its files: {RULES}");
            case.scan();
            if is_asked_between || project == last {
                let own = is_filed_alike(&case, "/w/tree", "behind the scan");
                assert_eq!(own, Some(id(project)), "{RULES}");
            }
        }
    }
}

/// A checkout is back with a project file that does not load. The scan notes no project of it, and its session waits for that one
/// scan alone.
#[test]
fn a_checkout_that_is_back_with_a_broken_file_waits_for_one_scan_alone() {
    let mut case = Case::new(shop());
    is_filed(&case, "/w/tree", "before");
    is_made_anew(&mut case, "id = ");
    let given = case.looked(&hook("/w/tree"), case.later());
    assert!(given.is_err(), "nobody read its files: {RULES}");
    case.scan();
    is_filed_alike(&case, "/w/tree", "behind the scan");
}

/// Whether the next scan was asked for since this was asked last.
fn is_woken(rounds: &Rounds) -> bool {
    let wanted = std::pin::pin!(rounds.wanted());
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    wanted.poll(&mut context).is_ready()
}

/// What the files declare was made before, so the first phase asks for none of the folders that they name. It ends between the two
/// phases, as a pass of the picture begins. The session goes by it all the same, and not by one that is made of folders for which
/// nobody asked.
#[test]
fn what_the_files_declare_is_not_made_anew_between_the_two_phases() {
    let case = Case::new(shop());
    case.node.turns(Some(Turn {
        after: 0,
        most: None,
        folders: vec!["/v".into()],
        does: Does::Fails(io::ErrorKind::TimedOut),
    }));
    let below = Below {
        of: case.scans[1].adds(None),
        picture: case.picture.clone(),
        last: Mutex::default(),
        rounds: Arc::default(),
        back: Mutex::default(),
        grounds: case.scans[1].of_places(None),
    };
    let folder = hook(TREE);
    case.picture.look_all_over(&folder, picture_waits());
    let of = Search::of_a_session(&folder);
    let mut first = below.found(&of, None);
    for _ in 0..9 {
        if first.is_err() {
            is_at_rest(&case.picture);
            first = below.found(&of, None);
        }
    }
    let first = first.expect("it is known").expect("a checkout holds it");
    let ready = below.known(&of, None);
    let ready = ready.unwrap_or_else(|unread| panic!("{unread:?}: {RULES}"));
    case.picture.asks_again();
    let given = below.takes(&of, &ready);
    let given = given.expect("it is known").expect("a checkout holds it");
    let at = |of: &Arc<dyn Declarations>| Arc::as_ptr(of).cast::<()>();
    assert_eq!(at(&given), at(&first), "Below::takes in below.rs: {RULES}");
    is_at_rest(&case.picture);
}

/// A checkout is back, and the system refuses its folder to the scan that reads it. The session waits for the next scan, so it is
/// filed by the project of the checkout as by the disk. Behind a few of them it waits no more.
#[test]
fn a_session_waits_for_another_scan_where_one_did_not_find_its_checkout() {
    let text = format!("id = \"{}\"\nname = \"p4\"\n", id(4));
    for refused in 1..=SCANS {
        let mut case = Case::new(shop());
        is_filed(&case, "/w/tree", "before");
        is_made_anew(&mut case, &text);
        for scan in 1..=refused {
            let given = case.looked(&hook("/w/tree"), case.later());
            assert!(
                given.is_err(),
                "{scan} of {refused}: nobody read it: {RULES}"
            );
            assert_eq!(
                is_woken(&case.scans[1].rounds()),
                scan == 1,
                "{scan} of {refused}: the first is asked for at once, and the others come in their time: {RULES}"
            );
            case.node.turns(Some(Turn {
                after: 0,
                most: None,
                folders: vec!["/w/tree".into()],
                does: Does::Fails(io::ErrorKind::PermissionDenied),
            }));
            case.scan();
            case.node.turns(None);
        }
        let of = hook("/w/tree");
        if refused == SCANS {
            assert!(case.looked(&of, case.later()).is_ok(), "{RULES}");
            continue;
        }
        let given = case.looked(&of, case.later());
        assert!(given.is_err(), "{refused}: no scan found it yet: {RULES}");
        case.scan();
        let own = is_filed_alike(&case, "/w/tree", "behind the scan that found it");
        assert_eq!(own, Some(id(4)), "{RULES}");
    }
}

/// A session waits for the scan that reads a checkout which is back. While one is at work, however long it stands still at another
/// drive, that is a drive that gives no answer, so the wait has no end by a day. Where none is, as behind one that panicked, it has.
#[test]
fn a_session_waits_for_a_scan_for_as_long_as_one_is_at_work() {
    let text = format!("id = \"{}\"\nname = \"p4\"\n", id(4));
    let mut case = Case::new(shop());
    is_filed(&case, "/w/tree", "before");
    is_made_anew(&mut case, &text);
    let ends = || {
        case.picture.asks_again();
        is_at_rest(&case.picture);
        let known = case.by_picture.is_known(&hook("/w/tree"), None);
        known.expect_err("nobody read it").ends()
    };
    let rounds = case.scans[1].rounds();
    assert_eq!(ends(), EndsWith::WithADay, "none is at work: {RULES}");
    let scan = rounds.begins();
    assert_eq!(ends(), EndsWith::WithAnAnswer, "one is at work: {RULES}");
    drop(scan);
    assert_eq!(ends(), EndsWith::WithADay, "it panicked: {RULES}");
}

/// Another thread gives the registry a checkout, as one that places a worker does. Its file names a folder that nobody asked for,
/// so nobody knows by which policies a decision of shadow mode would go.
#[test]
fn no_policy_is_known_before_the_folders_of_the_files_are() {
    let node = shop();
    node.declares(LAB, 3, None, &["/k/new"]);
    let case = Case::new(node);
    assert!(case.by_picture.known_policies().is_ok(), "{RULES}");
    let looks = case.scans[1].adds(None).looks;
    lock(&looks.registry).add_repository(Path::new(LAB), &*case.node);
    assert!(case.by_picture.known_policies().is_err(), "{RULES}");
    is_at_rest(&case.picture);
    assert!(case.by_picture.known_policies().is_ok(), "{RULES}");
}

/// What is made of the files is kept for good where each folder answered, for as long as it is so where one gives no answer, and
/// not at all while one was not asked for.
#[test]
fn what_is_made_is_kept_as_its_folders_are_known() {
    let case = Case::new(shop());
    let looks = case.scans[1].adds(None).looks;
    let lasts = |named: &str| {
        let told = Told::new(&looks.holds.places, &case.picture);
        told.resolve(&folder(named));
        told.lasts()
    };
    let (here, away) = ("/v/here", "/v/away");
    case.node.turns(Some(Turn {
        after: 0,
        most: None,
        folders: vec![away.into()],
        does: Does::Hangs,
    }));
    for named in [here, away] {
        // The question sends a reader to the disk, which may say that it hangs before the question ends. The folder gives no
        // answer then, and what is made is kept. So the disk says so only behind the question.
        let untold = lock(&case.node.bell);
        assert!(matches!(lasts(named), Lasts::NotAtAll), "{named}: {RULES}");
        drop(untold);
        let of = Search::lies(folder(named), None);
        case.picture.looks_for(&of, picture_waits());
    }
    assert!(matches!(lasts(here), Lasts::Always), "{RULES}");
    assert!(matches!(lasts(away), Lasts::While(_)), "{RULES}");
    case.node.turns(None);
}

/// The checkout of a folder that the log names is looked for where no link of a repository leads there, as whoever may write to a
/// repository would say otherwise which folders are asked for. The paths of the node are not whole ones on Windows, and nobody walks
/// to such a path (`Whose::checkout_at`).
#[cfg(unix)]
#[test]
fn a_folder_of_the_log_is_looked_for_behind_no_link_of_a_repository() {
    let node = shop();
    node.leads("/w/shop/lab", LAB);
    let case = Case::new(node);
    let beside = folder(HIVE);
    let looks = |path: &str| {
        let path = folder(path);
        // The search comes first, and then the folders that the files name which it finds.
        let known = (0..3).any(|_| {
            let known = case.by_picture.knows_of_the_log(&path, &beside);
            is_at_rest(&case.picture);
            known
        });
        assert!(known, "{path:?}: {RULES}");
        for checkouts in [&case.by_disk, &case.by_picture] {
            let known = checkouts.of_the_log(&path, &beside, &*case.node);
            assert!(known.is_ok(), "{path:?}: {RULES}");
        }
        let [disk, picture] = case.roots();
        assert_eq!(picture, disk, "{path:?}: {RULES}");
        picture.contains(&Root::Repository(LAB.into()))
    };
    assert!(!looks("/w/shop/lab"), "behind the link: {RULES}");
    assert!(looks(LAB), "by itself: {RULES}");
}

/// The hub takes the files of a checkout that a session brought with the next scan, which says how many came.
#[test]
fn the_next_scan_gives_the_hub_what_a_session_brought() {
    let mut case = Case::new(shop());
    is_filed(&case, TREE, "the first session");
    case.passes_by(Duration::from_millis(SCAN_EVERY_MS));
    let mut lines = case
        .scans
        .each_mut()
        .map(|scan| scan.scan().map(|(_, line)| line));
    let picture = lines[1].take();
    assert!(picture.is_some(), "{RULES}");
    assert_eq!(picture, lines[0].take(), "{RULES}");
}

/// A folder that the files name lies on a drive that is away. What they declare is made once then and not for each session that
/// begins, and so are the policies. It is made anew once the folder answers, and with each pass of the picture, since what nobody
/// asks for any more is not asked again.
#[test]
fn what_the_files_declare_is_made_once_while_a_folder_that_they_name_is_silent() {
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let node = shop();
        // The policies go by the folders that a file in the home lists.
        let listed = format!(
            "id = \"{}\"\nname = \"p5\"\n[[workspace]]\npath = '/v/kept'\n",
            id(5)
        );
        node.writes(&format!("{HIVE}/projects/p5/project.toml"), &listed);
        let case = Case::new(node);
        case.node.turns(Some(Turn {
            after: 0,
            most: None,
            folders: vec!["/v".into()],
            does,
        }));
        let policied = Arc::clone(&case.scans[1].adds(None).looks.holds.policied);
        let made = |path: &str| {
            let given = case.looked(&hook(path), case.later());
            let given = given.unwrap_or_else(|not| panic!("{does:?}: {not:?}: {RULES}"));
            let given = given.expect("a checkout holds it");
            assert!(case.by_picture.known_policies().is_ok(), "{RULES}");
            let policies = lock(&policied).as_ref().map(|of| Arc::clone(&of.made));
            (given, policies.expect("they are kept"))
        };
        type Made = (Arc<dyn Declarations>, Arc<crate::daemon::defined::Policied>);
        let is_one = |one: &Made, other: &Made| {
            let at = |of: &Arc<dyn Declarations>| Arc::as_ptr(of).cast::<()>();
            [at(&one.0) == at(&other.0), Arc::ptr_eq(&one.1, &other.1)]
        };
        let by_its_name = |of: &Made| {
            let link = Spelling::of(System::MacOs, &folder("/w/link"));
            of.0.declared(ids().node, &link)
        };
        let first = made(TREE);
        assert_eq!(by_its_name(&first), Some(id(1)), "the premise: {RULES}");
        for path in [TREE, "/w/tree"] {
            assert_eq!(is_one(&first, &made(path)), [true; 2], "{does:?}: {RULES}");
        }
        case.picture.asks_again();
        let next = made(TREE);
        assert_eq!(is_one(&first, &next), [false; 2], "{does:?}: {RULES}");
        case.node.turns(None);
        if does != Does::Hangs {
            case.passes_by(AGAIN);
            case.picture.asks_again();
        }
        is_at_rest(&case.picture);
        let last = made(TREE);
        assert_eq!(is_one(&next, &last), [false; 2], "{does:?}: {RULES}");
        assert_eq!(by_its_name(&last), None, "{does:?}: by its place: {RULES}");
    }
}

/// The disk gives one question of the search no answer, or says once that nothing is there, as where a connection is made anew. It
/// is asked once more at once, so the session is filed within the same look.
#[test]
fn a_disk_that_fails_for_one_question_holds_up_no_session() {
    let roots = {
        let case = Case::new(shop());
        is_filed(&case, TREE, "a disk that answers");
        case.roots()[1].clone()
    };
    let by_a_file = Reported::in_a_transcript(folder(TREE), folder("/home/dev/.claude/projects/a"));
    for of in [hook(TREE), by_a_file] {
        for kind in [io::ErrorKind::TimedOut, io::ErrorKind::NotFound] {
            for after in 0.. {
                let told = format!("{of:?}: {kind:?} at question {after}");
                let case = Case::new(shop());
                case.node.turns(Some(Turn {
                    after,
                    most: Some(1),
                    folders: vec!["/w".into()],
                    does: Does::Fails(kind),
                }));
                let given = case.looked(&of, case.later());
                let given = given.unwrap_or_else(|not| panic!("{told}: {not:?}: {RULES}"));
                // A file that is said not to be there counts as one that is not, as by the disk.
                if kind == io::ErrorKind::TimedOut {
                    let own = filed(given.as_ref(), &[TREE]);
                    assert_eq!(own, [Some(id(2))], "{told}: {RULES}");
                    assert_eq!(case.roots()[1], roots, "{told}: {RULES}");
                }
                let turn = lock(&case.node.turn);
                if turn.as_ref().is_some_and(|turn| turn.most == Some(1)) {
                    assert!(after > 30, "{told}: {RULES}");
                    break;
                }
            }
        }
    }
}
