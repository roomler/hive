//! Files that stand and files that do not, on the disk of the machine that runs the test, and what a disk that gives no
//! answer costs. Nothing here holds a secret.

use std::path::PathBuf;
use std::sync::Mutex;

use hive_testkit::runner::home::Home;

use super::*;

/// The name of the file.
const NAME: &str = ".env.test";

/// A checkout of a project, with the file of its tests in the folder `app`.
struct Checkout {
    _home: Home,
    /// Its folder, to which no link leads.
    top: PathBuf,
}

impl Checkout {
    fn new(word: &str) -> Self {
        let home = Home::new(word).expect("a home");
        let led = fs::canonicalize(home.folder()).expect("it is there");
        let led = led.to_str().expect("a text");
        let top = Path::new(led.strip_prefix(r"\\?\").unwrap_or(led)).join("shop");
        fs::create_dir_all(top.join("app")).expect("a folder");
        fs::create_dir_all(top.join(".git")).expect("a folder");
        fs::write(top.join("app").join(NAME), "PORT=1").expect("a file");
        Self { _home: home, top }
    }

    /// The path of `name` in it.
    fn at(&self, name: &str) -> PathBuf {
        name.split('/')
            .fold(self.top.clone(), |at, name| at.join(name))
    }

    /// Whether its file stands, for a session that was started at `top`.
    fn stands_in(&self, top: &Path) -> bool {
        self.stands_for(top, top)
    }

    /// The same, for a session that was started in `started`, a folder of the checkout `top`.
    fn stands_for(&self, started: &Path, top: &Path) -> bool {
        let file = self.at("app/.env.test");
        let file: AllowedPath = text(&file).parse().expect("a path that can be allowed");
        let (folder, top) = (folder(started), folder(top));
        on_the_disk(&file, &Runs { folder, top })
    }
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a text")
}

fn folder(path: &Path) -> Folder {
    Folder::new(text(path)).expect("a folder")
}

/// A place on no disk.
fn in_the_shop() -> Runs {
    let top = Folder::new("/srv/shop").expect("a folder");
    let folder = top.clone();
    Runs { folder, top }
}

/// Whether `file` leads to itself. What cannot be looked at does not.
fn is(file: &Path) -> bool {
    is_itself(file).unwrap_or(false)
}

/// Makes `link` lead to the folder `target`: a link of the system, and on Windows a junction, which needs no right.
pub(in crate::sanitizer) fn leads(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a link");
    #[cfg(windows)]
    {
        let mut made = std::process::Command::new("cmd");
        made.args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target);
        let made = made.output().expect("cmd runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

#[test]
fn a_plain_file_at_its_own_path_stands_in_the_checkout_of_the_session() {
    let shop = Checkout::new("stands");
    assert!(shop.stands_in(&shop.top));
    // A session in no checkout runs in a folder, below which the file lies.
    assert!(shop.stands_in(&shop.at("app")));
}

/// What is no plain file, or is not there, does not stand, and neither does the file by another spelling of its path.
#[test]
fn nothing_but_a_plain_file_at_the_path_as_the_system_spells_it_is_itself() {
    let shop = Checkout::new("stands-plain");
    let file = shop.at("app/.env.test");
    assert!(is(&file));
    for other in [
        shop.at("app"),
        shop.at("app/.env"),
        shop.at("app/.env.test/.env"),
        shop.at("app/../app/.env.test"),
        // On Linux another file, and elsewhere another spelling of this one.
        shop.at("app/.ENV.test"),
        shop.at("App/.env.test"),
        PathBuf::from("app/.env.test"),
        PathBuf::from(NAME),
    ] {
        assert!(!is(&other), "{}", other.display());
    }
    #[cfg(windows)]
    for other in [
        format!(r"\\?\{}", text(&file)),
        format!("{}::$DATA", text(&file)),
        format!("{}.", text(&file)),
        text(&file).replace(r"\app\", r"\app\.\"),
    ] {
        assert!(!is(Path::new(&other)), "{other}");
    }
}

/// An entry spells a letter with its mark as one sign alone. Where the name on the disk has the mark behind the letter, a Mac
/// finds the file by the entry all the same, but gives back another spelling, so the file does not stand.
#[test]
fn a_file_whose_name_has_a_mark_apart_does_not_stand_by_the_letter_as_one_sign() {
    let shop = Checkout::new("stands-marks");
    fs::write(shop.at("app/.env.e\u{301}"), "PORT=1\n").expect("a file");
    let as_one = shop.at("app/.env.\u{e9}");
    assert_eq!(as_one.is_file(), cfg!(target_os = "macos"));
    assert!(!is(&as_one));
    let allowed = text(&as_one).parse::<AllowedPath>();
    assert!(allowed.is_ok(), "an entry can spell it so");
}

/// The file is taken away after the person allowed its path, and something that leads to another file is put there.
#[test]
fn a_file_that_was_put_in_the_place_of_the_allowed_one_does_not_stand() {
    let shop = Checkout::new("stands-swapped");
    let file = shop.at("app/.env.test");
    let secret = shop.top.with_file_name("secret.txt");
    fs::write(&secret, "not of the project").expect("a file");
    let goes = || fs::remove_file(&file).expect("the file goes");

    // A folder of the name, in which a search would look at each file.
    goes();
    fs::create_dir(&file).expect("a folder");
    fs::write(file.join("secret.txt"), "not of the project").expect("a file");
    assert!(!shop.stands_in(&shop.top));
    fs::remove_dir_all(&file).expect("the folder goes");
    fs::write(&file, "PORT=1").expect("a file");
    // A second name of another file, which no path shows.
    goes();
    fs::hard_link(&secret, &file).expect("a hard link");
    assert!(!shop.stands_in(&shop.top));
    goes();
    fs::write(&file, "PORT=1").expect("a file");
    assert!(shop.stands_in(&shop.top));
    // A second name of the file itself: who has it can put another text into the file from elsewhere.
    fs::hard_link(&file, shop.top.with_file_name("second.txt")).expect("a hard link");
    assert!(!shop.stands_in(&shop.top));

    #[cfg(unix)]
    {
        // A pipe has one name as a file has, and whoever writes into it chooses what is read.
        goes();
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.expect("mkfifo runs").success());
        assert!(!shop.stands_in(&shop.top));
        goes();
        std::os::unix::fs::symlink(&secret, &file).expect("a link");
        assert!(!shop.stands_in(&shop.top));
        // Also one that leads to a file of the same project.
        goes();
        fs::write(shop.at("app/other"), "PORT=1").expect("a file");
        std::os::unix::fs::symlink("other", &file).expect("a link");
        assert!(!shop.stands_in(&shop.top));
    }
}

/// A folder on the way is taken away, and a link to another folder is put there.
#[test]
fn a_file_behind_a_link_on_its_way_does_not_stand() {
    let shop = Checkout::new("stands-way");
    let elsewhere = shop.top.with_file_name("elsewhere");
    fs::create_dir_all(&elsewhere).expect("a folder");
    fs::write(elsewhere.join(NAME), "not of the project").expect("a file");
    fs::rename(shop.at("app"), shop.at("moved")).expect("it moves");
    leads(&shop.at("app"), &elsewhere);
    assert_eq!(
        fs::read(shop.at("app/.env.test")).expect("it reads"),
        b"not of the project"
    );
    assert!(!shop.stands_in(&shop.top));
    // Nor where the link leads to a folder of the same project.
    #[cfg(unix)]
    fs::remove_file(shop.at("app")).expect("the link goes");
    #[cfg(windows)]
    fs::remove_dir(shop.at("app")).expect("the junction goes");
    leads(&shop.at("app"), &shop.at("moved"));
    assert!(!shop.stands_in(&shop.top));
}

/// A repository can say that it is any project. So the file stands for a session that runs in its own checkout alone, and
/// in no folder above it or beside it.
#[test]
fn a_file_stands_for_a_session_in_its_own_checkout_alone() {
    let shop = Checkout::new("stands-top");
    let above = shop.top.parent().expect("a folder").to_owned();
    let beside = above.join("sho");
    fs::create_dir_all(beside.join(".hive")).expect("a folder");
    for (top, why) in [
        (beside.clone(), "beside it"),
        (above.join("shop2"), "of a name that begins like it"),
        (shop.at("moved"), "within it, and not above the file"),
        (above.clone(), "above the checkout of the file"),
    ] {
        assert!(!shop.stands_in(&top), "{why}");
    }
    // Without the checkout between the two the folder above is that of the file.
    fs::remove_dir(shop.at(".git")).expect("it goes");
    assert!(shop.stands_in(&above));
    // A worktree and a submodule have a file of that name, and a project has a file of its own.
    fs::write(shop.at("app/.git"), "gitdir: elsewhere").expect("a file");
    assert!(!shop.stands_in(&shop.top) && shop.stands_in(&shop.at("app")));
    fs::remove_file(shop.at("app/.git")).expect("it goes");
    fs::create_dir_all(shop.at("app/.hive")).expect("a folder");
    assert!(shop.stands_in(&shop.top));
    fs::write(shop.at("app/.hive/project.toml"), "").expect("a file");
    assert!(!shop.stands_in(&shop.top) && shop.stands_in(&shop.at("app")));
}

/// Hive records the checkout of a folder once. Where a checkout or a project was made since on the way from the folder of the
/// session up to it, the session is of that one.
#[test]
fn a_file_does_not_stand_where_the_folder_of_the_session_became_another_checkout() {
    let shop = Checkout::new("stands-became");
    let started = shop.at("parts/one");
    fs::create_dir_all(&started).expect("a folder");
    assert!(shop.stands_for(&started, &shop.top));
    for top in ["parts/one", "parts"] {
        let git = shop.at(top).join(".git");
        fs::write(&git, "gitdir: elsewhere").expect("a file");
        assert!(!shop.stands_for(&started, &shop.top), "{top}");
        fs::remove_file(&git).expect("it goes");
    }
    let hive = shop.at("parts/one/.hive");
    fs::create_dir_all(&hive).expect("a folder");
    assert!(shop.stands_for(&started, &shop.top));
    fs::write(hive.join("project.toml"), "").expect("a file");
    assert!(!shop.stands_for(&started, &shop.top));
    // A folder that is not below that top is of none.
    let above = shop.top.parent().expect("a folder");
    assert!(!shop.stands_for(above, &shop.top));
}

/// The folder in which Hive found the session is taken away, and a link to a folder of another checkout is put there. No top
/// lies on the way as it is spelled, and the session is of the other one.
#[test]
fn a_file_does_not_stand_where_the_folder_of_the_session_leads_elsewhere() {
    let shop = Checkout::new("stands-led");
    let (started, moved) = (shop.at("parts"), shop.at("moved"));
    let elsewhere = shop.top.with_file_name("elsewhere").join("parts");
    for folder in [&started, &elsewhere] {
        fs::create_dir_all(folder).expect("a folder");
    }
    fs::write(elsewhere.with_file_name(".git"), "gitdir: elsewhere").expect("a file");
    assert!(shop.stands_for(&started, &shop.top));
    fs::rename(&started, &moved).expect("it moves");
    assert!(!shop.stands_for(&started, &shop.top), "it is gone");
    leads(&started, &elsewhere);
    assert!(!shop.stands_for(&started, &shop.top));
    assert!(shop.stands_for(&moved, &shop.top));
}

/// The top of the checkout of the session is taken away, and a link to the checkout of the file is put there. The session was
/// never of that one.
#[test]
fn a_file_does_not_stand_where_the_top_of_the_session_leads_to_its_checkout() {
    let shop = Checkout::new("stands-top-led");
    let copy = shop.top.with_file_name("copy");
    fs::create_dir_all(copy.join("app")).expect("a folder");
    fs::create_dir_all(copy.join(".git")).expect("a folder");
    let app = copy.join("app");
    assert!(!shop.stands_in(&copy) && !shop.stands_for(&app, &copy));
    fs::rename(&copy, shop.top.with_file_name("moved")).expect("it moves");
    leads(&copy, &shop.top);
    assert!(!shop.stands_in(&copy) && !shop.stands_for(&app, &copy));
    // Nor for a session that was started in the checkout of the file, by the name of the link.
    assert!(shop.stands_in(&shop.top) && !shop.stands_for(&shop.top, &copy));
}

/// Where the disk says neither that a checkout begins there nor that none does, the way ends. A file in the place of a folder
/// gives such an answer on Unix.
#[test]
#[cfg(unix)]
fn a_folder_that_cannot_be_looked_into_ends_the_way() {
    let shop = Checkout::new("stands-unknown");
    let runs = Runs {
        folder: folder(&shop.top),
        top: folder(&shop.top),
    };
    assert!(lies_in(&shop.at("app/.env.test"), &runs));
    assert!(!lies_in(&shop.at("app/.env.test/x"), &runs));
}

/// The top is found by the folder that it is, and not by its text: on Windows and on macOS a folder has a name in any case.
#[test]
#[cfg(any(windows, target_os = "macos"))]
fn the_top_of_the_checkout_is_found_in_another_case() {
    let shop = Checkout::new("stands-case");
    let other = shop.top.with_file_name("SHOP");
    assert!(shop.stands_in(&other) && shop.stands_for(&shop.at("app"), &other));
}

/// A folder of Windows can be one in which case counts, and hold two checkouts whose names differ by case alone.
#[test]
#[cfg(windows)]
fn a_checkout_whose_name_differs_by_case_is_another_one() {
    let top = folder(Path::new(r"C:\of-no-disk\shop"));
    assert!(reaches(
        Path::new(r"C:\of-no-disk\shop\app").ancestors(),
        &top
    ));
    assert!(!reaches(
        Path::new(r"C:\of-no-disk\Shop\app").ancestors(),
        &top
    ));
}

/// A disk that gives no answer keeps no call waiting for long, and once a few looks wait for it, not at all. When it
/// answers again, files stand again.
#[test]
fn a_disk_that_gives_no_answer_lets_no_file_stand() {
    let file: AllowedPath = "/srv/shop/.env.test".parse().expect("a path");
    let runs = in_the_shop();
    let (goes, waits) = mpsc::channel::<()>();
    let waits = Mutex::new(waits);
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    let look: Look = Arc::new(move |_, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        // It ends with an error once nobody can send any more.
        let _ = waits.lock().expect("the lock").recv();
        true
    });
    let silent = Stands::by(look, Duration::ZERO);
    for _ in 0..2 * LOOKS {
        assert!(!silent.says(&file, &runs));
    }
    assert_eq!(silent.running.load(Ordering::SeqCst), LOOKS);
    drop(goes);
    while silent.running.load(Ordering::SeqCst) > 0 {
        thread::yield_now();
    }
    assert_eq!(asked.load(Ordering::SeqCst), LOOKS);
    let answers = Stands {
        within: Duration::from_secs(60),
        ..silent
    };
    assert!(answers.says(&file, &runs));
}

/// A look that ends on a fault is no yes, and leaves its place.
#[test]
fn a_look_that_ends_on_a_fault_lets_no_file_stand() {
    let file: AllowedPath = "/srv/shop/.env.test".parse().expect("a path");
    let runs = in_the_shop();
    let faulty = Stands::by(Arc::new(|_, _| panic!("a fault")), Duration::from_secs(60));
    for _ in 0..2 * LOOKS {
        assert!(!faulty.says(&file, &runs));
    }
}
