//! The folder that a session reports of itself, for which the search of the ingest has the last word. The generated nodes hold
//! that it finds the same (`maze.rs`). Here stands who asks for it, when, and that nothing else is asked for so.

use hive_registry::file::Reached;

use super::*;

/// Where the rule is stated.
const REPORTED: &str = "the doc of Reported in crates/hive/src/daemon/picture/asked.rs";

/// The folder of a session, which is a link that its repository keeps, and where it leads: to another machine.
const WEB: &str = "/work/shop/web";
const CEDAR: &str = "/net/cedar/web";

/// Another folder on that machine, to which nobody's session went.
const DOCS: &str = "/work/shop/parts";

fn reported(folder: &str) -> Reported {
    Reported::by_a_hook(named(Path::new(folder)))
}

/// A repository with two links to another machine.
fn case() -> Case {
    let case = Case::with(["/work/shop", "/work/till", WEB, DOCS]);
    case.disk
        .files
        .write(Path::new("/work/shop/.git/HEAD"), b"");
    case.disk.leads(WEB, CEDAR);
    case.disk.leads(DOCS, "/net/cedar/parts");
    case
}

impl Case {
    /// What is known of the folder of a session, by the folder in which it lies.
    fn lies(&self, folder: &str) -> Result<Option<String>, NotRead> {
        let known = self.picture.reported(&reported(folder))?;
        Ok(known.given.resolved.map(|at| at.as_str().to_owned()))
    }

    /// Holds that the system followed the link `link` alone, for the search of the ingest, and forgets it.
    pub(in crate::daemon) fn follows_for_the_search(&self, link: &str) {
        let followed = std::mem::take(&mut *lock(&self.disk.followed));
        let is_of_the_search = |at: &PathBuf| at.starts_with(link);
        assert!(!followed.is_empty(), "the premise");
        assert!(
            followed.iter().all(is_of_the_search),
            "{followed:?}: {REPORTED}"
        );
    }
}

/// A session works on another machine through a link of its repository. It is filed by where it works, and nobody else who
/// asks for that path or beside it comes to that machine: no scan, no file that names it, and no folder that somebody made
/// canonical.
#[test]
fn the_folder_of_a_session_alone_is_searched_for_by_its_text() {
    let case = case();
    let web = named(Path::new(WEB));
    let others = || {
        case.picture.look(Path::new(WEB), WITHIN);
        let _ = case.picture.placed(&web);
        let _ = (case.picture).placed_beside(&web, &named(Path::new("/work/till")));
        let asks = |files: &dyn Files, places: &dyn Resolve| {
            for at in [WEB, DOCS].map(Path::new) {
                let _ = (files.items(at), files.canonical(at), files.read(&file(WEB)));
                let _ = (places.resolve(&named(at)), files.entries(at));
            }
        };
        let _ = case.picture.pass().made(asks);
        let _ = case.picture.memory().made(asks);
        case.is_at_rest();
        assert_eq!(case.disk.count("/net/cedar"), 0, "{REPORTED}");
        assert_eq!(case.disk.count(&format!("{WEB}/")), 0, "{REPORTED}");
        let known = case.picture.placed(&web).expect(REPORTED);
        assert_eq!(known.given, Resolution::default(), "{REPORTED}");
    };
    others();
    let looked = case.picture.look_at(&reported(WEB), WITHIN);
    assert_eq!(looked, Looked::Now, "{REPORTED}");
    assert_eq!(case.lies(WEB), Ok(Some(CEDAR.into())), "{REPORTED}");
    case.follows_for_the_search(WEB);
    lock(&case.disk.asked).clear();
    others();
    // It stays known, and nobody asks for it again.
    assert_eq!(case.lies(WEB), Ok(Some(CEDAR.into())), "{REPORTED}");
    assert!(lock(&case.disk.followed).is_empty(), "{REPORTED}");
}

/// The other machine gives no answer. Whoever asks for the folder waits for none, the reading of another folder goes on, and
/// the answer counts when it comes, also of the question that was out all the time.
#[test]
fn a_search_that_hangs_holds_up_nobody_and_counts_when_it_comes() {
    let case = case();
    case.disk.turns(CEDAR, Some(Does::Hangs));
    let web = reported(WEB);
    assert_eq!(case.picture.look_at(&web, WITHIN), Looked::Unknown);
    for _ in 0..3 {
        let not = case.lies(WEB).expect_err(REPORTED);
        assert!(
            not.why.is_none_or(|why| !why.is_unjudged()),
            "it waits: {REPORTED}"
        );
        case.picture.asks_again();
    }
    let till = reported("/work/till");
    assert_eq!(case.picture.look_at(&till, WITHIN), Looked::Now);
    case.hears(0..=0);
    case.disk.turns(CEDAR, None);
    case.is_at_rest();
    case.hears(1..=2);
    assert_eq!(case.lies(WEB), Ok(Some(CEDAR.into())), "{REPORTED}");
    case.follows_for_the_search(WEB);
}

/// The search has no error. Where the disk gives up under it, that is no word on the folder: the session waits, and what is
/// known of it once is what the disk says then.
#[test]
fn a_search_under_which_the_disk_gives_up_found_nothing_out() {
    let case = case();
    let gives_up = Does::GivesUp(io::ErrorKind::HostUnreachable);
    case.disk.turns(CEDAR, Some(gives_up));
    case.picture.look_at(&reported(WEB), WITHIN);
    let why = case.lies(WEB).expect_err(REPORTED).why.expect("a reason");
    assert!(!why.is_unjudged(), "{why}: {REPORTED}");
    assert_eq!(case.silent(), [WEB], "{REPORTED}");
    case.disk.turns(CEDAR, None);
    case.passes_by(AGAIN);
    case.picture.asks_again();
    case.is_at_rest();
    assert_eq!(case.lies(WEB), Ok(Some(CEDAR.into())), "{REPORTED}");
    assert_eq!(case.silent(), [""; 0], "{REPORTED}");
    case.follows_for_the_search(WEB);
}

/// The drive of a session gives no answer to the walk. A search would ask it once more and wait as long again, so none is made.
/// The search follows the link, and in its end the case holds that nobody did.
#[test]
fn a_drive_without_an_answer_is_asked_by_no_search() {
    let (all, there) = ("/work/all", "/Volumes/Kept/all");
    let case = Case::with([there]);
    case.disk.leads(all, there);
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns("/Volumes/Kept", Some(gives_up));
    let looked = case.picture.look_at(&reported(all), WITHIN);
    assert_eq!(looked, Looked::Unknown, "{REPORTED}");
    let why = case.lies(all).expect_err(REPORTED).why.expect("a reason");
    assert!(!why.is_unjudged(), "{why}: {REPORTED}");
}

/// The drive of a session gives up, and so does the search that is made for its transcript. The folder is one without an answer
/// then, and it is asked for again.
#[test]
fn a_folder_of_a_transcript_that_the_system_gave_up_is_asked_for_again() {
    let there = "/Volumes/Kept/all";
    let case = Case::with([there]);
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns("/Volumes/Kept", Some(gives_up));
    let folder =
        Reported::in_a_transcript(named(Path::new(there)), named(Path::new("/work/files")));
    let looked = case.picture.look_at(&folder, WITHIN);
    assert_eq!(looked, Looked::Unknown, "{REPORTED}");
    let not = case.picture.reported(&folder).expect_err(REPORTED);
    assert!(not.why.expect("a reason").is_of_the_disk(), "{REPORTED}");
    assert_eq!(case.silent(), [there], "{REPORTED}");
    case.disk.turns("/Volumes/Kept", None);
    case.passes_by(AGAIN);
    case.picture.asks_again();
    case.is_at_rest();
    let known = case.picture.reported(&folder).expect(REPORTED);
    assert!(known.given.resolved.is_some(), "{REPORTED}");
}

/// The disk gave no answer to one question of the search alone. So the search found nothing where a folder stands, and it is made
/// once more.
#[test]
fn a_folder_that_was_away_for_a_moment_is_searched_for_once_more() {
    let case = case();
    case.disk.left.store(1, Ordering::SeqCst);
    case.disk.turns(CEDAR, Some(Does::Blinks));
    case.picture.look_at(&reported(WEB), WITHIN);
    assert_eq!(case.disk.left.load(Ordering::SeqCst), 0, "the premise");
    assert_eq!(case.lies(WEB), Ok(Some(CEDAR.into())), "{REPORTED}");
    case.follows_for_the_search(WEB);
}

/// The folder of a session lies behind a link, and nothing is where that leads: its drive is away. The search of the ingest
/// finds no checkout there, and that it finds nothing says nothing. So the session waits until the drive is back.
#[test]
fn a_session_behind_a_link_to_nothing_waits() {
    let case = Case::with(["/work/till"]);
    let all = "/work/all";
    case.disk.leads(all, "/Volumes/Kept/all");
    assert_eq!(
        case.picture.look_at(&reported(all), WITHIN),
        Looked::Unknown
    );
    let why = case.lies(all).expect_err(REPORTED).why.expect("a reason");
    assert!(!why.is_unjudged(), "{why}: {REPORTED}");
    assert!(why.leads_to_nothing(), "{why}: {REPORTED}");
    case.disk.files.write(Path::new("/Volumes/Kept/all/a"), b"");
    case.passes_by(AGAIN);
    case.picture.asks_again();
    case.is_at_rest();
    let there = Ok(Some("/Volumes/Kept/all".to_owned()));
    assert_eq!(case.lies(all), there, "{REPORTED}");
    case.follows_for_the_search(all);
}

/// Many links lead to a share. The disk says of each that nothing is there, and then the share is there and hangs. Few of them
/// are asked from then on. What the disk said before is no reason any more for any of them, asked or not, so whoever waits for
/// one waits until the share answers. Once it says again that nothing is there, each has that reason again, in its turn, but for
/// one that hangs on.
#[test]
fn what_a_share_said_before_it_hung_is_no_reason_for_any_of_its_folders() {
    let share = "/Volumes/Share";
    let case = Case::with(["/work/till"]);
    let mut all = Vec::new();
    for n in 0..3 * LATE {
        let link = format!("/work/all/shop-{n}");
        case.disk.leads(&link, &format!("{share}/shop-{n}"));
        all.push(reported(&link));
    }
    let ends = || {
        case.passes_by(AGAIN);
        case.picture.pass();
        case.has_told();
        let ends = |of: &Reported| {
            let known = case.picture.reported_or_not(of, None);
            let unread = known.expect_err(REPORTED);
            let why = unread.not.why.as_ref();
            (unread.ends(), why.is_some_and(Why::leads_to_nothing))
        };
        all.iter().map(ends).collect::<Vec<_>>()
    };
    let is_gone = |one: &(EndsWith, bool)| *one == (EndsWith::WithADay, true);
    let waits_on = |one: &(EndsWith, bool)| one.0 == EndsWith::WithAnAnswer;
    let (gone, hangs) = (
        Some(Does::GivesUp(io::ErrorKind::NotFound)),
        Some(Does::Hangs),
    );
    case.disk.turns(share, gone);
    let each_is_gone = || (0..4 * all.len()).any(|_| ends().iter().all(is_gone));
    assert!(each_is_gone(), "the premise");
    case.disk.turns(share, hangs);
    // The first of them that are asked say so for all.
    ends();
    for minute in 0..150 {
        assert!(ends().iter().all(waits_on), "{minute}: {REPORTED}");
    }
    // What stands first counts, so the share says it of each other one.
    let one = format!("{share}/shop-3");
    case.disk.turns(&one, hangs);
    case.disk.turns(share, gone);
    let but_one = |all: &Vec<_>| {
        let mut others = all.iter().enumerate();
        others.all(|(n, one)| if n == 3 { waits_on(one) } else { is_gone(one) })
    };
    assert!((0..4 * all.len()).any(|_| but_one(&ends())), "{REPORTED}");
    case.disk.turns(&one, gone);
    assert!(each_is_gone(), "{REPORTED}");
    case.follows_for_the_search("/work/all");
}

/// A session runs in a folder that is there. The file of git in it names a repository behind a link, and nothing is where that
/// leads. The disk said all that it knows: the session has its folder and no checkout, and does not wait for that drive.
#[test]
fn a_folder_that_is_there_waits_for_no_repository_behind_a_link_to_nothing() {
    let tree = "/work/tree";
    let case = Case::with([tree]);
    case.disk.leads("/work/all", "/Volumes/Kept/all");
    let git = Path::new("/work/tree/.git");
    case.disk
        .files
        .write(git, b"gitdir: /work/all/.git/worktrees/tree\n");
    let looked = case.picture.look_at(&reported(tree), WITHIN);
    assert_eq!(looked, Looked::Now, "{REPORTED}");
    assert_eq!(case.lies(tree), Ok(Some(tree.into())), "{REPORTED}");
}

/// Two errors for the question for a final path: of a driver that knows no such function, of which no rule here knows
/// anything, and of a drive that gave up.
#[cfg(windows)]
const NO_FUNCTION_AND_GAVE_UP: (i32, i32) = (1, 53);
#[cfg(unix)]
const NO_FUNCTION_AND_GAVE_UP: (i32, i32) = (libc::ENOTTY, libc::ETIMEDOUT);

/// The driver of a folder answers each question but that for its final path, and no waiting brings one. The session is filed as
/// the search says, with no folder: by the way that a walk goes, and through a link of its repository to another machine.
#[test]
fn a_folder_whose_driver_gives_no_final_path_is_filed_as_the_search_says() {
    let (no_function, gave_up) = NO_FUNCTION_AND_GAVE_UP;
    for (folder, of_the_driver) in [("/work/shop", "/work/shop"), (WEB, CEDAR)] {
        for (raw, waits) in [(no_function, false), (gave_up, true)] {
            let case = case();
            *lock(&case.disk.nameless) = Some((of_the_driver.into(), raw));
            case.picture.look_at(&reported(folder), WITHIN);
            let lies = case.lies(folder);
            if waits {
                // Nor does anybody else know where it lies, who follows no link of a repository.
                case.picture.look(Path::new(folder), WITHIN);
                let to_others = case.picture.placed(&named(Path::new(folder))).err();
                assert_eq!(to_others.is_none(), folder == WEB, "{folder}: {REPORTED}");
                for not in [lies.err(), to_others].into_iter().flatten() {
                    let why = not.why.expect("a reason");
                    assert!(!why.is_unjudged(), "{folder}: {why}: {REPORTED}");
                }
                assert_eq!(case.silent(), [folder], "{REPORTED}");
            } else {
                assert_eq!(lies, Ok(None), "{folder}: {REPORTED}");
                assert!(case.silent().is_empty(), "{folder}: {REPORTED}");
            }
            lock(&case.disk.followed).retain(|at| !at.starts_with(WEB));
        }
    }
}

/// The driver gave that error and the folder is away since: its card was pulled. That says nothing of the folder, so the session
/// waits, and so does whoever else asks where it lies.
#[test]
fn a_folder_that_goes_away_over_its_final_path_is_waited_for() {
    let (no_function, _) = NO_FUNCTION_AND_GAVE_UP;
    for (folder, of_the_driver) in [("/work/shop", "/work/shop"), (WEB, CEDAR)] {
        for goes_at in 1.. {
            let case = case();
            *lock(&case.disk.nameless) = Some((of_the_driver.into(), no_function));
            case.disk.goes_at.store(goes_at, Ordering::SeqCst);
            case.picture.look_at(&reported(folder), WITHIN);
            let lies = case.lies(folder);
            let is_gone = case.disk.goes_at.load(Ordering::SeqCst) == 0;
            lock(&case.disk.followed).retain(|at| !at.starts_with(WEB));
            if !is_gone {
                // All that it asks for a final path was asked before.
                assert!(goes_at > 2, "the premise");
                break;
            }
            let why = lies.expect_err(REPORTED).why.expect("a reason");
            assert!(!why.is_unjudged(), "{folder}, {goes_at}: {why}: {REPORTED}");
        }
    }
    let case = case();
    *lock(&case.disk.nameless) = Some(("/work/shop".into(), no_function));
    case.disk.goes_at.store(3, Ordering::SeqCst);
    case.picture.look(Path::new("/work/shop"), WITHIN);
    let not = case.picture.placed(&named(Path::new("/work/shop")));
    assert_eq!(case.disk.goes_at.load(Ordering::SeqCst), 0, "the premise");
    let why = not.expect_err(REPORTED).why.expect("a reason");
    assert!(!why.is_unjudged(), "{why}: {REPORTED}");
}

/// The driver fails some questions for the final path of a folder by an error of which no rule knows, and answers those between
/// them and after them. Whoever hears its error asks once more, so the session gets its folder.
#[test]
fn a_folder_whose_driver_fails_for_a_moment_is_found() {
    let (no_function, _) = NO_FUNCTION_AND_GAVE_UP;
    for (folder, of_the_driver) in [("/work/shop", "/work/shop"), (WEB, CEDAR)] {
        let lies = |names_at: usize| {
            let case = case();
            *lock(&case.disk.nameless) = Some((of_the_driver.into(), no_function));
            case.disk.names_at.store(names_at, Ordering::SeqCst);
            case.picture.look_at(&reported(folder), WITHIN);
            let lies = case.lies(folder);
            lock(&case.disk.followed).retain(|at| !at.starts_with(WEB));
            (lies, names_at - case.disk.names_at.load(Ordering::SeqCst))
        };
        let (never, asked) = lies(1_000);
        assert_eq!(never, Ok(None), "the premise");
        assert!(asked > 2, "the premise");
        for names_at in 1..asked {
            let (lies, _) = lies(names_at);
            let expected = Ok(Some(of_the_driver.to_owned()));
            assert_eq!(lies, expected, "{folder}, {names_at}: {REPORTED}");
        }
    }
}

/// Below an automounted folder each name is a machine. A session in that folder itself, by its own name and not by a link to it,
/// which gives no final path, is filed as the search says, and nobody asks for a machine that is called as the mark of a repository.
#[test]
fn no_machine_is_asked_for_a_mark() {
    let (no_function, _) = NO_FUNCTION_AND_GAVE_UP;
    for (folder, asked) in [("/net", 0), ("/work/shop", 1)] {
        let case = Case::with(["/net/cedar", "/work/shop"]);
        *lock(&case.disk.nameless) = Some((folder.into(), no_function));
        case.picture.look_at(&reported(folder), WITHIN);
        assert_eq!(case.lies(folder), Ok(None), "{folder}: {REPORTED}");
        let of_marks = case.disk.count(&format!("{folder}/.git"));
        assert_eq!(of_marks.min(1), asked, "{folder}: {REPORTED}");
    }
}

/// The registry has an error of its own for a way that is not there and whose drive may be out. It says no more than that, though
/// it is of the kind by which the system gives up.
#[test]
fn a_way_that_the_registry_finds_away_leads_to_nothing() {
    let (link, end) = if cfg!(windows) {
        (r"C:\work\all", r"D:\all")
    } else {
        ("/work/all", "/Volumes/Kept/all")
    };
    let case = Case::with([if cfg!(windows) {
        r"C:\work\till"
    } else {
        "/work/till"
    }]);
    case.disk.leads(link, end);
    let reached = Whose::of(None).checkout_at(&*case.disk, Path::new(link));
    let Reached::Unknown(error) = reached else {
        panic!("the premise: {reached:?}");
    };
    let why = Why::of(&error);
    assert!(why.leads_to_nothing(), "{why}: {REPORTED}");
    let why = Why::of(&error.kind().into());
    assert!(!why.leads_to_nothing(), "the system gave up: {REPORTED}");
}

/// The drive of a session is out, so not even the top of it is there. Nothing says whether the folder is gone with it, so the
/// session waits for it as for one behind a link to nothing.
#[cfg(windows)]
#[test]
fn a_session_on_a_drive_that_is_out_waits() {
    let shop = r"D:\shop";
    let case = Case::with([r"C:\work\till"]);
    case.picture.look_at(&reported(shop), WITHIN);
    let why = case.lies(shop).expect_err(REPORTED).why.expect("a reason");
    assert!(why.leads_to_nothing(), "{why}: {REPORTED}");
    case.disk.files.write(Path::new(r"D:\shop\a"), b"");
    case.passes_by(AGAIN);
    case.picture.asks_again();
    case.is_at_rest();
    assert_eq!(case.lies(shop), Ok(Some(shop.into())), "{REPORTED}");
}

/// The clock was set back by hours since somebody asked for the folder. The answer is from after now, so it is asked for anew.
#[test]
fn an_answer_from_after_now_is_none_of_this_moment() {
    let shop = "/work/shop";
    let case = Case::with([shop]);
    case.picture.look_at(&reported(shop), WITHIN);
    assert!(case.lies(shop).is_ok(), "the premise");
    case.clock
        .set("2026-03-01T04:00:00.000Z".parse().expect("a time"));
    assert!(case.lies(shop).is_err(), "{REPORTED}");
    case.is_at_rest();
    assert_eq!(case.lies(shop), Ok(Some(shop.into())), "{REPORTED}");
}

/// A link in the folder of a session, or beside it, leads to a drive that is away for good. What lies in such a folder is not
/// known then. Where a session works is asked of the way there alone, so none waits for that link.
#[test]
fn a_link_that_leads_away_beside_a_session_holds_up_nobody() {
    let shop = "/work/shop";
    let case = Case::with([shop, "/Volumes/Gone/old"]);
    for link in ["/work/shop/old", "/work/old"] {
        case.disk.leads(link, "/Volumes/Gone/old");
    }
    case.disk.turns(
        "/Volumes/Gone",
        Some(Does::GivesUp(io::ErrorKind::TimedOut)),
    );
    let old = |folder: &str| {
        of(&case.picture.memory(), |files| {
            files.items(Path::new(folder))
        })
    };
    for folder in [shop, "/work"] {
        let _ = old(folder);
    }
    case.is_at_rest();
    for folder in [shop, "/work"] {
        assert!(old(folder).is_err(), "the premise: {folder}");
    }
    assert_eq!(
        case.picture.look_at(&reported(shop), WITHIN),
        Looked::Now,
        "{REPORTED}"
    );
    assert_eq!(case.lies(shop), Ok(Some(shop.into())), "{REPORTED}");
}

/// The drain begins a pass and waits for nothing in it. It finds what is late all the same, so no hook waits for that, and it
/// leaves nothing for which a later pass would wait.
#[test]
fn a_pass_for_which_nobody_waits_finds_what_is_late() {
    let shop = "/work/shop";
    let case = Case::with([shop, "/work/till"]);
    case.pass([shop]);
    case.is_at_rest();
    lock(&case.disk.asked).clear();
    case.disk.turns(shop, Some(Does::Dawdles));
    case.picture.asks_again();
    assert!(!lock(&case.picture.of.state).awaits_any(), "{REPORTED}");
    case.hang_all_at(shop);
    assert_eq!(case.silent(), [""; 0], "it may answer still: {REPORTED}");
    case.passes_by(SOON);
    case.picture.asks_again();
    assert_eq!(case.silent(), [shop], "{REPORTED}");
    case.disk.turns(shop, None);
}

/// Something else comes to stand where a session began before: a link leads elsewhere, or a checkout is made of a folder.
/// Whoever looks has it read, and what he finds counts from then on.
#[test]
fn each_look_finds_what_stands_there_by_then() {
    let case = Case::with(["/work/shop", "/work/till"]);
    for to in ["/work/shop", "/work/till", "/work/shop"] {
        case.disk.leads("/work/now", to);
        let looked = case.picture.look_at(&reported("/work/now"), WITHIN);
        assert_eq!(looked, Looked::Now, "{REPORTED}");
        assert_eq!(case.lies("/work/now"), Ok(Some(to.into())), "{REPORTED}");
    }
    let checkout = || {
        let known = case.picture.reported(&reported("/work/till"));
        known.expect(REPORTED).given.checkout
    };
    case.picture.look_at(&reported("/work/till"), WITHIN);
    assert_eq!(checkout(), None, "{REPORTED}");
    case.disk
        .files
        .write(Path::new("/work/till/.git/HEAD"), b"");
    case.picture.look_at(&reported("/work/till"), WITHIN);
    assert!(checkout().is_some(), "{REPORTED}");
}

/// A session keeps the project that it begins with. So what somebody found in its folder before files none, while the folder
/// gives answers: it is asked for anew, also where no pass begins. Of a folder that gives none the last one stands, however
/// old it is.
#[test]
fn an_old_answer_counts_only_where_the_folder_gives_none_now() {
    let shop = "/work/shop";
    let case = Case::with([shop]);
    let beside = named(Path::new("/home/dev"));
    let both = || {
        let of_a_file = case.picture.placed_beside(&named(Path::new(shop)), &beside);
        let known = [case.lies(shop).is_ok(), of_a_file.is_ok()];
        case.is_at_rest();
        known
    };
    assert_eq!(both(), [false; 2], "nobody asked yet");
    assert_eq!(both(), [true; 2], "{REPORTED}");
    case.passes_by(LATELY);
    assert_eq!(both(), [true; 2], "{REPORTED}");
    case.passes_by(Duration::from_millis(1));
    let known = case.lies(shop);
    assert!(
        matches!(known, Err(NotRead { why: None, .. })),
        "{known:?}: {REPORTED}"
    );
    case.is_at_rest();
    assert_eq!(
        both(),
        [true, false],
        "each is asked for by itself: {REPORTED}"
    );
    assert_eq!(both(), [true; 2], "{REPORTED}");

    case.disk
        .turns(shop, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    case.picture.look_at(&reported(shop), WITHIN);
    assert_eq!(case.silent(), [shop], "the premise");
    let of_silence = case.picture.reported(&reported("/work/shop/parts"));
    let why = of_silence.expect_err("nobody asked for it").why;
    let is_for_good = why.as_ref().is_some_and(Why::leads_to_nothing);
    assert!(!is_for_good, "{why:?}: {REPORTED}");
    case.passes_by(60 * LATELY);
    assert_eq!(both(), [true, false], "it is asked before that: {REPORTED}");
    assert_eq!(both(), [true; 2], "{REPORTED}");
}

/// Whoever was told that an old answer is none hears of the next one.
#[test]
fn whoever_was_told_of_an_old_answer_hears_of_the_next_one() {
    let shop = "/work/shop";
    let case = Case::with([shop]);
    case.picture.look_at(&reported(shop), WITHIN);
    case.is_at_rest();
    assert!(case.lies(shop).is_ok(), "the premise");
    case.is_at_rest();
    case.passes_by(LATELY + Duration::from_millis(1));
    let before = case.woken();
    assert!(case.lies(shop).is_err(), "the premise");
    case.hears(before + 1..=before + 1);
}

/// A session may work in the folder that Hive keeps in a checkout. That it gives no answer says nothing of the checkout.
#[test]
fn the_folder_of_a_session_is_a_place_of_its_own() {
    let roles = "/work/shop/.hive/roles";
    let case = Case::with(["/work/shop", roles]);
    case.disk
        .turns(roles, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    assert!(case.lies(roles).is_err(), "nobody asked yet");
    case.is_at_rest();
    assert_eq!(case.silent(), [roles], "{REPORTED}");
}

/// The search by the text finds the folder. It is made once then.
#[test]
fn a_folder_that_is_found_is_searched_for_once() {
    let case = case();
    case.disk.resolve(&named(Path::new(WEB)));
    let of_one_search = case.disk.count(CEDAR);
    assert!(of_one_search > 0, "the premise");
    case.picture.look_at(&reported(WEB), WITHIN);
    assert!(case.lies(WEB).is_ok(), "the premise");
    assert_eq!(case.disk.count(CEDAR), of_one_search, "{REPORTED}");
    case.follows_for_the_search(WEB);
}

/// A hook looks for a shorter time than a pass does. That it goes without an answer says nothing of the folder to the others,
/// for whom it has the whole time.
#[test]
fn a_short_look_makes_no_folder_late() {
    let case = Case::with(["/work/shop"]);
    case.disk.turns("/work/shop", Some(Does::Dawdles));
    let shop = reported("/work/shop");
    let looked = case.picture.look_at(&shop, Duration::ZERO);
    assert_eq!(looked, Looked::Unknown, "{REPORTED}");
    assert_eq!(case.silent(), [""; 0], "{REPORTED}");
    case.disk.turns("/work/shop", None);
    case.is_at_rest();
    assert_eq!(case.lies("/work/shop"), Ok(Some("/work/shop".to_owned())));
}

/// Below a distribution of WSL Windows says of a link that it reads none, and of a closed folder that nobody may look. That is an
/// answer of the disk, and nobody can judge by it: nobody waits for it, and the place is not silent. That the server is away is
/// none.
#[cfg(windows)]
#[test]
fn below_wsl_nobody_waits_for_what_the_disk_did_say() {
    let folder = r"\\wsl.localhost\deb\home\dev\shop";
    for (kind, is_told) in [
        (io::ErrorKind::PermissionDenied, true),
        (io::ErrorKind::Other, true),
        (io::ErrorKind::TimedOut, false),
        (io::ErrorKind::HostUnreachable, false),
    ] {
        let case = Case::with([r"\\wsl.localhost\deb\home\dev\shop"]);
        case.disk
            .turns(r"\\wsl.localhost\deb\home", Some(Does::GivesUp(kind)));
        for _ in 0..2 {
            case.picture.look(Path::new(folder), WITHIN);
        }
        let not = case.picture.placed(&named(Path::new(folder)));
        let why = not.expect_err(REPORTED).why.expect("a reason");
        assert_eq!(why.is_unjudged(), is_told, "{kind}: {REPORTED}");
        assert_eq!(case.silent().is_empty(), is_told, "{kind}: {REPORTED}");
    }
}
