//! Roots and the files below them, on disk (layer `integration`, on the three systems): a root is
//! its folder whatever spelling named it; a kept project knows its path; only a regular file is
//! read, and a repository's files stay within its checkout.

use std::path::{Path, PathBuf};

use hive_core::time::Timestamp;
use hive_registry::file::{Disk, Memory, Root};
use hive_registry::kind::Kinds;
use hive_registry::kinds::every;
use hive_registry::kinds::project::{ProjectKind, tree};
use hive_registry::kinds::role::RoleKind;
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{Origin, Registry, Snapshot, load};
use hive_testkit::runner::home::Home;

/// The clean fixtures: a home and two repositories that load without a problem.
fn clean() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("clean")
}

/// The problems of a snapshot, as `hive check` prints them.
fn lines(snapshot: &Snapshot) -> Vec<String> {
    snapshot.problems().iter().map(Problem::to_string).collect()
}

/// A time of the simulated clock.
fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_767_225_600_000).unwrap_or(Timestamp::MIN)
}

#[test]
fn one_checkout_under_two_spellings_is_one_root() {
    let clean = clean();
    let home = Root::Home(clean.join("installation"));
    let given = clean.join("repo-a");
    let once = load(
        &every(),
        &[home.clone(), Root::Repository(given.clone())],
        &Disk,
    );
    assert_eq!(lines(&once), Vec::<String>::new());
    let around = given.join(".hive").join("..");
    let twice = load(
        &every(),
        &[
            home.clone(),
            Root::Repository(given.clone()),
            Root::Repository(around.clone()),
        ],
        &Disk,
    );
    assert_eq!(lines(&twice), lines(&once));
    assert_eq!(tree(&twice), tree(&once));
    // The root keeps the spelling that came first.
    assert_eq!(twice.roots(), once.roots());
    let backwards = load(
        &every(),
        &[
            home,
            Root::Repository(around.clone()),
            Root::Repository(given),
        ],
        &Disk,
    );
    assert!(backwards.roots().contains(&Root::Repository(around)));
    assert_eq!(lines(&backwards), Vec::<String>::new());
    assert_eq!(tree(&backwards).projects.len(), tree(&once).projects.len());
}

#[test]
fn a_repository_added_twice_under_two_spellings_is_one_root() {
    let clean = clean();
    let mut registry = Registry::new(every(), &clean.join("installation"));
    registry.load(&Disk, at());
    let given = clean.join("repo-a");
    let first = registry.add_repository(&given, &Disk);
    let mut spellings = vec![given.join(".hive").join("..")];
    if cfg!(windows) {
        // Windows folds the case of a name.
        spellings.push(PathBuf::from(
            given.display().to_string().replace("repo-a", "REPO-A"),
        ));
    }
    for spelling in spellings {
        let again = registry.add_repository(&spelling, &Disk);
        assert_eq!(
            registry.repositories(),
            std::slice::from_ref(&given),
            "{}",
            spelling.display()
        );
        assert_eq!(lines(&again), Vec::<String>::new());
        assert_eq!(tree(&again), tree(&first));
    }
}

/// The path of a file below a folder, its names joined one at a time.
fn below(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_owned(), |file, name| file.join(name))
}

#[test]
fn a_kept_project_has_its_path_below_the_projects_folder_of_its_home() {
    // Homes whose own path holds a folder `projects`, as `HIVE_HOME` may put one, and one that
    // holds none.
    for home in ["work/projects/hive", "projects", "u/.hive"] {
        let home = below(Path::new(""), home);
        let memory = Memory::new();
        memory.write(
            &below(&home, "projects/clients/project.toml"),
            b"id = \"019a3c00-0000-7000-8000-000000000001\"\n",
        );
        memory.write(
            &below(&home, "projects/clients/acme/project.toml"),
            b"id = \"019a3c00-0000-7000-8000-000000000002\"\nname = \"acme\"\nparent = \"clients\"\n",
        );
        memory.write(
            &below(&home, "projects/projects/project.toml"),
            b"id = \"019a3c00-0000-7000-8000-000000000003\"\n",
        );
        let snapshot = load(
            &Kinds::new().with(ProjectKind),
            &[Root::Home(home.clone())],
            &memory,
        );
        assert_eq!(lines(&snapshot), Vec::<String>::new(), "{}", home.display());
        let paths: Vec<String> = snapshot
            .all::<ProjectKind>()
            .iter()
            .map(|one| {
                one.definition
                    .path
                    .names()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .collect();
        assert_eq!(
            paths,
            ["clients", "clients/acme", "projects"],
            "{}",
            home.display()
        );
        let placed = tree(&snapshot);
        assert_eq!(placed.projects.len(), 3, "{}", home.display());
        let acme = placed
            .projects
            .iter()
            .find(|project| project.name.as_str() == "acme")
            .and_then(|project| project.parent);
        assert_eq!(acme, Some(placed.projects[0].id), "{}", home.display());
    }
}

/// A role, as the home and a repository hold one.
const ROLE: &str = "---\ndescription: Reviews a change.\n---\nYou review.\n";

/// A project file of a repository.
const PROJECT: &str = "id = \"019a3c00-0000-7000-8000-000000000006\"\nname = \"shop\"\n";

/// Writes a file, with the folders above it.
fn write(file: &Path, text: &str) {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
    }
    std::fs::write(file, text).unwrap_or_else(|error| panic!("{error}"));
}

/// Makes a link to a folder: a link of the system, or on Windows, where a link needs a right that
/// a person may not hold, a junction, as the test kit makes one.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap_or_else(|error| panic!("{error}"));
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(target, link).is_err() {
        // `mklink` reads a `/` as the start of a switch, so each path is written again from its
        // parts, with the separator of the system alone.
        let link: PathBuf = link.components().collect();
        let target: PathBuf = target.components().collect();
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// The problems of a snapshot by the end of their file's path, with `/`, and their code.
fn codes(snapshot: &Snapshot) -> Vec<(String, Code)> {
    snapshot
        .problems()
        .iter()
        .map(|problem| {
            let file = problem.file.replace('\\', "/");
            let at = file
                .find("repo/")
                .or_else(|| file.find("home/"))
                .unwrap_or(0);
            (file[at..].to_owned(), problem.code)
        })
        .collect()
}

/// The roles of a snapshot, by the root they come from and their path.
fn roles(snapshot: &Snapshot) -> Vec<(bool, String)> {
    snapshot
        .all::<RoleKind>()
        .iter()
        .map(|role| {
            let in_repository = matches!(&role.origin, Origin::Root(root) if root.in_repository());
            (in_repository, role.path.as_str().to_owned())
        })
        .collect()
}

/// The checkout `repo` in a folder, `place`, named in the spelling of `place`, with a home and a
/// folder outside beside it. Each link is made with its target written whole in that spelling,
/// which the text of the link keeps: `.hive/roles` leads out of the checkout and is refused,
/// unread, and `.hive/swarms` leads within it and is followed. In the home, a link is followed
/// wherever it leads. The file behind the link within has an ending that no kind reads, so what is
/// said of it does not depend on which kinds are built.
fn a_link_out_is_refused_and_a_link_within_is_followed(place: &Path) {
    let checkout = place.join("repo");
    let home = place.join("home");
    write(&checkout.join(".hive").join("project.toml"), PROJECT);
    let outside = place.join("outside");
    write(&outside.join("private.md"), ROLE);
    std::fs::create_dir_all(&home).unwrap_or_else(|error| panic!("{error}"));
    link_folder(&outside, &checkout.join(".hive").join("roles"));
    write(&checkout.join("shared").join("swarms").join("x.txt"), "");
    link_folder(
        &checkout.join("shared").join("swarms"),
        &checkout.join(".hive").join("swarms"),
    );
    link_folder(&outside, &home.join("roles"));

    let roots = [Root::Home(home), Root::Repository(checkout)];
    let snapshot = load(&every(), &roots, &Disk);
    assert_eq!(
        codes(&snapshot),
        [
            ("repo/.hive/roles".to_owned(), Code::LeavesCheckout),
            ("repo/.hive/swarms/x.txt".to_owned(), Code::UnknownFile),
        ],
        "the checkout named {}",
        place.display()
    );
    assert_eq!(
        roles(&snapshot),
        [(false, "roles/private.md".to_owned())],
        "the checkout named {}",
        place.display()
    );
}

/// The short spelling of a folder, as `cmd` gives it (`%~s`), where the volume made a short name
/// for a name of its path, as Windows makes `RUNNER~1` for a name longer than eight letters and
/// three; `None` where it made none, as on a volume that makes no short names.
#[cfg(windows)]
fn short_spelling(folder: &Path) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt as _;
    // `/U` writes the answer in UTF-16, so that a name outside ASCII comes whole.
    let asked = std::process::Command::new("cmd")
        .raw_arg(format!(
            "/D /U /C for %I in (\"{}\") do @echo %~sI",
            folder.display()
        ))
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(asked.status.success(), "cmd spells the folder: {asked:?}");
    let units: Vec<u16> = asked
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let short = PathBuf::from(String::from_utf16_lossy(&units).trim());
    let canonical = |folder: &Path| {
        std::fs::canonicalize(folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
    };
    assert_eq!(canonical(&short), canonical(folder), "{}", short.display());
    let spelt = |folder: &Path| folder.to_string_lossy().to_lowercase();
    (spelt(&short) != spelt(folder)).then_some(short)
}

#[test]
fn a_folder_of_a_repository_that_leaves_its_checkout_is_refused_and_not_read() {
    let place = Home::new("roots-leave-folder").unwrap_or_else(|error| panic!("{error}"));
    // The checkout as the kit names its place. On the hosted runner of Windows that place lies in
    // a folder named by a short name, `RUNNER~1`, and on macOS under `/var`, a link.
    a_link_out_is_refused_and_a_link_within_is_followed(place.folder());

    // A `.hive/` that leaves its checkout is refused whole.
    let other = place.folder().join("other");
    write(&other.join(".hive").join("project.toml"), PROJECT);
    let linked = place.folder().join("linked");
    std::fs::create_dir_all(&linked).unwrap_or_else(|error| panic!("{error}"));
    link_folder(&other.join(".hive"), &linked.join(".hive"));
    let snapshot = load(&every(), &[Root::Repository(linked)], &Disk);
    let refused: Vec<(String, Code)> = snapshot
        .problems()
        .iter()
        .map(|problem| (problem.file.replace('\\', "/"), problem.code))
        .collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].0.ends_with("linked/.hive"), "{refused:?}");
    assert_eq!(refused[0].1, Code::LeavesCheckout);
    assert_eq!(snapshot.files(), every_shipped());
}

/// The test above on a checkout named through a link to it, on every system: a link whose text
/// uses that name is within the checkout, as one that uses its canonical path is.
#[test]
fn a_checkout_named_through_a_link_to_it_knows_its_links_by_that_name() {
    let place = Home::new("roots-named-link").unwrap_or_else(|error| panic!("{error}"));
    let real = place.folder().join("real");
    std::fs::create_dir_all(&real).unwrap_or_else(|error| panic!("{error}"));
    link_folder(&real, &place.folder().join("repo"));
    a_link_out_is_refused_and_a_link_within_is_followed(place.folder());
}

/// What stands behind a link holds while the end of the link is away, as on a drive that is taken
/// out: a checkout, the kept projects, and a folder of the home. What is known to be gone goes.
#[test]
fn what_loaded_behind_a_link_holds_while_the_end_of_the_link_is_away() {
    let place = Home::new("roots-link-away").unwrap_or_else(|error| panic!("{error}"));
    let [drive, away, home, repo] =
        ["drive", "away", "home", "repo"].map(|name| place.folder().join(name));
    write(&drive.join("repo/.hive/project.toml"), PROJECT);
    let kept = "id = \"019a3c00-0000-7000-8000-000000000007\"\n";
    write(&drive.join("kept/project.toml"), kept);
    write(&drive.join("roles/one.md"), ROLE);
    std::fs::create_dir_all(home.join("projects")).unwrap_or_else(|error| panic!("{error}"));
    link_folder(&drive.join("repo"), &repo);
    link_folder(&drive.join("kept"), &home.join("projects").join("kept"));
    link_folder(&drive.join("roles"), &home.join("roles"));
    let moved = |from: &Path, to: &Path| {
        std::fs::rename(from, to).unwrap_or_else(|error| panic!("{error}"));
    };
    let mut registry = Registry::new(every(), &home);
    registry.load(&Disk, at());
    let before = registry.add_repository(&repo, &Disk);
    assert_eq!(codes(&before), []);
    let held = |snapshot: &Snapshot| (snapshot.all::<ProjectKind>().len(), roles(snapshot).len());
    assert_eq!(held(&before), (2, 1));

    moved(&drive, &away);
    assert!(
        registry
            .scan(&Disk, at())
            .is_none_or(|changed| changed.files.is_empty())
    );
    let now = registry.current();
    assert_eq!(held(&now), (2, 1));
    assert_eq!(now.roots(), before.roots());
    let folders = ["home/projects/kept", "home/roles", "repo/.hive"];
    let mut told = codes(&now);
    told.sort_by(|one, other| one.0.cmp(&other.0));
    assert_eq!(
        told,
        folders.map(|folder| (folder.to_owned(), Code::Unreadable))
    );

    // It is back without the checkout, whose link leads nowhere still, and without the role.
    std::fs::remove_file(away.join("roles/one.md")).unwrap_or_else(|error| panic!("{error}"));
    moved(&away.join("repo"), &place.folder().join("other"));
    moved(&away, &drive);
    registry.scan(&Disk, at());
    let now = registry.current();
    assert_eq!(held(&now), (2, 0));
    assert_eq!(codes(&now), [("repo/.hive".to_owned(), Code::Unreadable)]);

    // A checkout that was deleted, with no link to it, is known to be gone.
    let plain = place.folder().join("plain");
    write(
        &plain.join(".hive/project.toml"),
        &PROJECT.replace("06", "08").replace("shop", "plain"),
    );
    assert_eq!(held(&registry.add_repository(&plain, &Disk)), (3, 0));
    std::fs::remove_dir_all(&plain).unwrap_or_else(|error| panic!("{error}"));
    registry.scan(&Disk, at());
    let now = registry.current();
    assert_eq!(held(&now), (2, 0));
    assert_eq!(codes(&now), [("repo/.hive".to_owned(), Code::Unreadable)]);

    // The checkout is back, and its file is gone.
    moved(&place.folder().join("other"), &drive.join("repo"));
    std::fs::remove_dir_all(drive.join("repo/.hive")).unwrap_or_else(|error| panic!("{error}"));
    registry.scan(&Disk, at());
    let now = registry.current();
    assert_eq!(held(&now), (1, 0));
    assert_eq!(codes(&now), []);
}

/// The test of the links of a checkout on one named by its short name, on Windows where the volume makes short
/// names: a link whose text uses that name is within the checkout. Where the volume makes none,
/// the test says so and passes over.
#[cfg(windows)]
#[test]
fn a_checkout_named_by_its_short_name_knows_its_links_by_that_name() {
    let place = Home::new("roots-named-short").unwrap_or_else(|error| panic!("{error}"));
    let full = place.folder().join("named-in-full");
    std::fs::create_dir_all(&full).unwrap_or_else(|error| panic!("{error}"));
    let Some(short) = short_spelling(&full) else {
        eprintln!("this volume makes no short names: the test holds nothing");
        return;
    };
    a_link_out_is_refused_and_a_link_within_is_followed(&short);
}

/// How many files the kinds ship.
fn every_shipped() -> usize {
    load(&every(), &[], &Disk).files()
}

/// Windows reads a name such as `CON` as a device where a path is not written in full, and a
/// read of the console waits for typing. The registry opens a file by its canonical path, so such
/// a file is read as a file: here it gives the problem of its name, which no role may have.
#[cfg(windows)]
#[test]
fn a_file_with_the_name_of_a_device_is_read_as_a_file() {
    let place = Home::new("roots-device-name").unwrap_or_else(|error| panic!("{error}"));
    let home = std::fs::canonicalize(place.folder()).unwrap_or_else(|error| panic!("{error}"));
    let names = ["AUX.md", "CON.md", "nul.md"];
    for name in names {
        // The canonical path, which starts with `\\?\`, writes the name as a name.
        write(&home.join("roles").join(name), ROLE);
    }
    let snapshot = load(&every(), &[Root::Home(home)], &Disk);
    let said: Vec<(String, Code, &str)> = snapshot
        .problems()
        .iter()
        .map(|problem| {
            let name = problem
                .file
                .rsplit('\\')
                .next()
                .unwrap_or_default()
                .to_owned();
            let words = problem.message.split(',').next().unwrap_or_default();
            (name, problem.code, words)
        })
        .collect();
    let named = "the name of the file without `.md` is the role's name";
    assert_eq!(
        said,
        names.map(|name| (name.to_owned(), Code::WrongValue, named))
    );
}

/// A pipe and a socket under names that a kind reads, which only Unix makes in a folder: each is
/// `unreadable` at once, and a load does not wait for a writer that never comes.
#[cfg(unix)]
#[test]
fn what_is_no_regular_file_is_unreadable_and_never_waited_for() {
    let place = Home::new("roots-no-file").unwrap_or_else(|error| panic!("{error}"));
    let checkout = place.folder().join("repo");
    let hive = checkout.join(".hive");
    write(&hive.join("project.toml"), PROJECT);
    write(&hive.join("roles").join("writer.md"), ROLE);
    let pipe = hive.join("roles").join("reviewer.md");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(made.success(), "a pipe is made");
    let _socket = std::os::unix::net::UnixListener::bind(hive.join("router.toml"))
        .unwrap_or_else(|error| panic!("{error}"));
    let home = place.folder().join("home");
    std::fs::create_dir_all(&home).unwrap_or_else(|error| panic!("{error}"));

    let snapshot = load(
        &every(),
        &[Root::Home(home), Root::Repository(checkout)],
        &Disk,
    );
    assert_eq!(
        codes(&snapshot),
        [
            ("repo/.hive/roles/reviewer.md".to_owned(), Code::Unreadable),
            ("repo/.hive/router.toml".to_owned(), Code::Unreadable),
        ]
    );
    for problem in snapshot.problems() {
        assert!(problem.message.contains("no regular file"), "{problem}");
    }
    assert_eq!(roles(&snapshot), [(true, "roles/writer.md".to_owned())]);
}

/// A link of a file in a repository is followed within its checkout and refused out of it, to a
/// file of the person's or to a device alike. In the home a link is followed wherever it leads.
#[cfg(unix)]
#[test]
fn a_file_of_a_repository_that_leaves_its_checkout_is_refused_and_not_read() {
    use std::os::unix::fs::symlink;
    let place = Home::new("roots-leave-file").unwrap_or_else(|error| panic!("{error}"));
    let checkout = place.folder().join("repo");
    let hive = checkout.join(".hive");
    write(&hive.join("project.toml"), PROJECT);
    let home = place.folder().join("home");
    let private = home.join("roles").join("private.md");
    write(&private, ROLE);
    let shared = checkout.join("docs").join("shared.md");
    write(&shared, ROLE);
    let linked = hive.join("roles");
    std::fs::create_dir_all(&linked).unwrap_or_else(|error| panic!("{error}"));
    for (target, link) in [
        (private.as_path(), linked.join("private.md")),
        (shared.as_path(), linked.join("shared.md")),
        (Path::new("/dev/null"), hive.join("router.toml")),
    ] {
        symlink(target, link).unwrap_or_else(|error| panic!("{error}"));
    }
    let outside = place.folder().join("outside.md");
    write(&outside, ROLE);
    symlink(&outside, home.join("roles").join("outside.md"))
        .unwrap_or_else(|error| panic!("{error}"));

    let snapshot = load(
        &every(),
        &[Root::Home(home), Root::Repository(checkout)],
        &Disk,
    );
    assert_eq!(
        codes(&snapshot),
        [
            (
                "repo/.hive/roles/private.md".to_owned(),
                Code::LeavesCheckout
            ),
            ("repo/.hive/router.toml".to_owned(), Code::LeavesCheckout),
        ]
    );
    assert_eq!(
        roles(&snapshot),
        [
            (false, "roles/outside.md".to_owned()),
            (false, "roles/private.md".to_owned()),
            (true, "roles/shared.md".to_owned()),
        ]
    );
}

/// The disk, where a writer in the checkout puts a link to a file outside it in the place of one
/// file, by a rename, after the walk listed that file and before it is read.
#[cfg(unix)]
struct Swapped {
    /// The file of the checkout whose place the link takes.
    file: PathBuf,
    /// The file outside the checkout that the link names.
    outside: PathBuf,
    /// Whether the link took the place of the file.
    done: std::sync::atomic::AtomicBool,
}

#[cfg(unix)]
impl Swapped {
    /// Puts the link in the place of the file, once, where a read asks for a file of its name.
    fn swap(&self, file: &Path) {
        use std::sync::atomic::Ordering;
        if file.file_name() != self.file.file_name() || self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        let beside = self.file.with_extension("new");
        std::os::unix::fs::symlink(&self.outside, &beside)
            .unwrap_or_else(|error| panic!("{error}"));
        std::fs::rename(&beside, &self.file).unwrap_or_else(|error| panic!("{error}"));
    }
}

#[cfg(unix)]
impl hive_registry::file::Files for Swapped {
    fn items(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
        Disk.items(folder)
    }

    fn stamp(&self, file: &Path) -> std::io::Result<Option<hive_registry::file::Stamp>> {
        Disk.stamp(file)
    }

    fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.swap(file);
        Disk.read(file)
    }

    fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
        Disk.canonical(path)
    }

    fn entries(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
        Disk.entries(folder)
    }

    fn standing(&self, path: &Path) -> std::io::Result<hive_registry::file::Standing> {
        Disk.standing(path)
    }

    fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.swap(file);
        Disk.read_here(file)
    }
}

/// A file of a repository that a link to a file outside its checkout replaces after the walk
/// listed it is not followed there: the read goes to the place that the walk worked out and
/// follows no link at its last name, so the file is `unreadable` for this load, and nothing of the
/// text outside is read.
#[cfg(unix)]
#[test]
fn a_file_that_a_link_out_replaces_before_its_read_is_unreadable() {
    let made = Home::new("roots-swapped").unwrap_or_else(|error| panic!("{error}"));
    let place = std::fs::canonicalize(made.folder()).unwrap_or_else(|error| panic!("{error}"));
    let checkout = place.join("repo");
    let hive = checkout.join(".hive");
    write(&hive.join("project.toml"), PROJECT);
    let file = hive.join("roles").join("writer.md");
    write(&file, ROLE);
    // The text outside breaks the grammar of a role, so a read of it would be said.
    let outside = place.join("outside.md");
    write(&outside, "---\nname: [\n---\n");
    let swapped = Swapped {
        file,
        outside,
        done: std::sync::atomic::AtomicBool::new(false),
    };

    let snapshot = load(&every(), &[Root::Repository(checkout)], &swapped);
    assert!(swapped.done.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(
        codes(&snapshot),
        [("repo/.hive/roles/writer.md".to_owned(), Code::Unreadable)]
    );
    assert!(roles(&snapshot).is_empty());
}

/// Names that no path of a definition can hold, as each system makes them: on Unix bytes that are
/// not UTF-8 and a `\`, on Windows a half of a pair of UTF-16.
fn unheld_names() -> Vec<std::ffi::OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        vec![
            std::ffi::OsString::from_vec(b"\xffreviewer.md".to_vec()),
            std::ffi::OsString::from("back\\slash.md"),
        ]
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt as _;
        let mut name: Vec<u16> = vec![0xD800];
        name.extend("reviewer.md".encode_utf16());
        vec![std::ffi::OsString::from_wide(&name)]
    }
    #[cfg(not(any(unix, windows)))]
    {
        Vec::new()
    }
}

/// The names of `names` that the file system of `place` takes, made once in a folder of their
/// own beside what a test loads, as a folder or as a file. A file system that keeps its names in
/// Unicode, as APFS on macOS, refuses a name that is not, with `EILSEQ`: such a name never reaches
/// the walk there, and the test says that it passes over it. A name that is Unicode is always
/// taken, or the test fails.
fn taken(place: &Path, names: Vec<std::ffi::OsString>, folder: bool) -> Vec<std::ffi::OsString> {
    let probe = place.join(if folder {
        "probe-folders"
    } else {
        "probe-files"
    });
    std::fs::create_dir_all(&probe).unwrap_or_else(|error| panic!("{error}"));
    names
        .into_iter()
        .filter(|name| {
            let path = probe.join(name);
            let made = if folder {
                std::fs::create_dir(&path)
            } else {
                std::fs::write(&path, "")
            };
            match made {
                Ok(()) => true,
                Err(error) if name.to_str().is_none() => {
                    eprintln!(
                        "the file system refuses the name {name:?}, which is not Unicode, so the walk \
                         never meets it here: {error}"
                    );
                    false
                }
                Err(error) => panic!("{name:?}: {error}"),
            }
        })
        .collect()
}

#[test]
fn a_name_that_the_walk_cannot_hold_is_said() {
    let place = Home::new("roots-names").unwrap_or_else(|error| panic!("{error}"));
    let checkout = place.folder().join("repo");
    let hive = checkout.join(".hive");
    write(&hive.join("project.toml"), PROJECT);
    let names = taken(place.folder(), unheld_names(), false);
    for name in &names {
        // A text that would not read, which nothing says without the warning.
        write(&hive.join("roles").join(name), "---\nname: [\n---\n");
    }
    let snapshot = load(&every(), &[Root::Repository(checkout)], &Disk);
    let said: Vec<(String, Code)> = snapshot
        .problems()
        .iter()
        .map(|problem| {
            let name = problem
                .file
                .rsplit(std::path::MAIN_SEPARATOR)
                .next()
                .unwrap_or_default();
            (name.to_owned(), problem.code)
        })
        .collect();
    let mut wanted: Vec<(String, Code)> = names
        .iter()
        .map(|name| (name.to_string_lossy().into_owned(), Code::UnknownFile))
        .collect();
    wanted.sort();
    let mut said_sorted = said.clone();
    said_sorted.sort();
    assert_eq!(said_sorted, wanted, "{said:?}");
    for problem in snapshot.problems() {
        assert!(
            problem.file.contains('\u{fffd}') || problem.file.contains('\\'),
            "{problem}"
        );
        assert_eq!(problem.severity, hive_registry::problem::Severity::Warning);
    }
}

/// Names of folders that no path can hold: on Unix a byte that is not UTF-8 and a `\`, on Windows
/// a half of a pair of UTF-16.
fn unheld_folders() -> Vec<std::ffi::OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        vec![
            std::ffi::OsString::from_vec(b"cl\xffient".to_vec()),
            std::ffi::OsString::from("a\\b"),
        ]
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt as _;
        let mut name: Vec<u16> = "cl".encode_utf16().collect();
        name.push(0xDC00);
        name.extend("ient".encode_utf16());
        vec![std::ffi::OsString::from_wide(&name)]
    }
    #[cfg(not(any(unix, windows)))]
    {
        Vec::new()
    }
}

/// A folder whose name the walk cannot hold is said where a kind reads its folder, and in the
/// folder of the kept projects, where it may hold a kept project: nothing below it goes
/// unchecked without a word.
#[test]
fn a_folder_whose_name_the_walk_cannot_hold_is_said() {
    let place = Home::new("roots-folder-names").unwrap_or_else(|error| panic!("{error}"));
    let home = place.folder().join("home");
    let checkout = place.folder().join("repo");
    write(&checkout.join(".hive").join("project.toml"), PROJECT);
    let projects = home.join("projects");
    write(
        &projects.join("good").join("project.toml"),
        "id = \"019a3c00-0000-7000-8000-000000000007\"\n",
    );
    let broken = "id = [\n";
    let names = taken(place.folder(), unheld_folders(), true);
    let mut wanted = Vec::new();
    for name in &names {
        // A kept project under such a name, one in the folder of a kept project, and a folder in
        // a folder that a kind reads: each holds a file that would not load.
        for folder in [
            projects.join(name),
            projects.join("good").join(name),
            checkout.join(".hive").join("roles").join(name),
        ] {
            write(&folder.join("project.toml"), broken);
            write(&folder.join("x.md"), "---\nname: [\n---\n");
            wanted.push(folder.to_string_lossy().into_owned());
        }
    }
    let snapshot = load(
        &every(),
        &[Root::Home(home), Root::Repository(checkout)],
        &Disk,
    );
    let mut said: Vec<(String, Code)> = snapshot
        .problems()
        .iter()
        .map(|problem| (problem.file.clone(), problem.code))
        .collect();
    said.sort();
    let mut wanted: Vec<(String, Code)> = wanted
        .into_iter()
        .map(|file| (file, Code::UnknownFile))
        .collect();
    wanted.sort();
    assert_eq!(said, wanted);
    for problem in snapshot.problems() {
        assert_eq!(problem.severity, hive_registry::problem::Severity::Warning);
        assert!(
            problem.message.contains("nothing in it is read"),
            "{problem}"
        );
    }
    // The good project is kept, and no other.
    assert_eq!(tree(&snapshot).projects.len(), 2);
    assert!(snapshot.all::<ProjectKind>().iter().all(|one| {
        !one.path.as_str().contains('\u{fffd}') && !one.path.as_str().contains('\\')
    }));
}

/// The disk, with every path that the registry asks of it kept.
#[derive(Default)]
struct Asked(std::sync::Mutex<Vec<PathBuf>>);

impl Asked {
    fn keep(&self, path: &Path) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(path.to_owned());
    }

    /// Every path asked, as the system compares it: without the `\\?\` form and, on Windows,
    /// without case.
    fn every(&self) -> Vec<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .map(|path| compared(path))
            .collect()
    }
}

/// A path as the system compares it.
fn compared(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if cfg!(windows) {
        PathBuf::from(text.to_lowercase())
    } else {
        PathBuf::from(text)
    }
}

impl hive_registry::file::Files for Asked {
    fn items(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
        self.keep(folder);
        Disk.items(folder)
    }

    fn stamp(&self, file: &Path) -> std::io::Result<Option<hive_registry::file::Stamp>> {
        self.keep(file);
        Disk.stamp(file)
    }

    fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.keep(file);
        Disk.read(file)
    }

    fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.keep(path);
        Disk.canonical(path)
    }

    fn entries(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
        self.keep(folder);
        Disk.entries(folder)
    }

    fn standing(&self, path: &Path) -> std::io::Result<hive_registry::file::Standing> {
        self.keep(path);
        Disk.standing(path)
    }

    fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
        self.keep(file);
        Disk.read_here(file)
    }
}

/// A folder by its canonical path, written as a person writes it: without the `\\?\` form, which
/// `mklink` does not take.
fn canonical_plain(folder: &Path) -> PathBuf {
    let canonical = std::fs::canonicalize(folder).unwrap_or_else(|error| panic!("{error}"));
    let text = canonical.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

/// A repository whose project file has an id of its own.
fn repository(place: &Path, name: &str, number: u8) -> PathBuf {
    let checkout = place.join(name);
    write(
        &checkout.join(".hive").join("project.toml"),
        &format!("id = \"019a3c00-0000-7000-8000-0000000001{number:02}\"\nname = \"{name}\"\n"),
    );
    checkout
}

/// A link of a repository is read and never followed out of its checkout: the registry asks
/// nothing of a place that a link names outside it, even where that place is not there, while a
/// link within the checkout is followed, through a chain to the bound of links.
#[test]
fn a_link_of_a_repository_is_read_and_never_followed_out_of_its_checkout() {
    let made = Home::new("roots-links-read").unwrap_or_else(|error| panic!("{error}"));
    let place = canonical_plain(made.folder());
    let outside = [
        place.join("out"),
        place.join("nowhere"),
        place.join("repo2"),
    ];
    write(&place.join("out").join("roles").join("private.md"), ROLE);
    write(&place.join("repo2").join("swarms").join("x.yaml"), "");

    let repo = repository(&place, "repo", 1);
    let hive = repo.join(".hive");
    write(&repo.join("docs").join("roles").join("inside.md"), ROLE);
    // Written whole: into the checkout, beside it in a folder whose name begins alike, and out to
    // a place that is not there. Within, to a name that is not there.
    link_folder(&repo.join("docs").join("roles"), &hive.join("roles"));
    link_folder(&place.join("repo2").join("swarms"), &hive.join("swarms"));
    link_folder(
        &place.join("nowhere").join("gone.toml"),
        &hive.join("gone.toml"),
    );
    link_folder(&repo.join("missing.toml"), &hive.join("router.toml"));
    // Out, under a name that no kind reads: at the top of `.hive/`, and in a folder that a kind
    // reads.
    link_folder(&place.join("out"), &hive.join("notes"));
    link_folder(
        &place.join("out"),
        &repo.join("docs").join("roles").join("away"),
    );

    // A chain within the checkout: the link of `.hive/` and 39 more, at the bound, and one more
    // beyond it.
    let mut checkouts = vec![repo.clone()];
    for (name, number, count) in [("bound", 2, 39), ("over", 3, 40)] {
        let checkout = repository(&place, name, number);
        write(&checkout.join("docs").join("roles").join("inside.md"), ROLE);
        let chain = checkout.join("chain");
        std::fs::create_dir_all(&chain).unwrap_or_else(|error| panic!("{error}"));
        for index in (1..=count).rev() {
            let target = if index == count {
                checkout.join("docs").join("roles")
            } else {
                chain.join(format!("l{}", index + 1))
            };
            link_folder(&target, &chain.join(format!("l{index}")));
        }
        link_folder(&chain.join("l1"), &checkout.join(".hive").join("roles"));
        checkouts.push(checkout);
    }

    let mut wanted = vec![
        ("over/.hive/roles".to_owned(), Code::Unreadable),
        ("repo/.hive/gone.toml".to_owned(), Code::LeavesCheckout),
        ("repo/.hive/notes".to_owned(), Code::LeavesCheckout),
        ("repo/.hive/roles/away".to_owned(), Code::LeavesCheckout),
        ("repo/.hive/router.toml".to_owned(), Code::Unreadable),
        ("repo/.hive/swarms".to_owned(), Code::LeavesCheckout),
    ];
    let mut wanted_roles = vec![
        (true, "roles/inside.md".to_owned()),
        (true, "roles/inside.md".to_owned()),
    ];

    // Texts that climb, which only a link of Unix holds: out through a link that is inside
    // (`in` to `sub`, and `sub/x` to `../../out`), and `a/../b` with `a` a link, which is
    // `docs/b` and never `b`.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        std::fs::create_dir_all(repo.join("sub")).unwrap_or_else(|error| panic!("{error}"));
        symlink("sub", repo.join("in")).unwrap_or_else(|error| panic!("{error}"));
        symlink("../../out", repo.join("sub").join("x")).unwrap_or_else(|error| panic!("{error}"));
        symlink("../in/x", hive.join("workflows")).unwrap_or_else(|error| panic!("{error}"));
        wanted.push(("repo/.hive/workflows".to_owned(), Code::LeavesCheckout));

        let bent = repository(&place, "bent", 4);
        write(&bent.join("docs").join("b").join("deep-b.md"), ROLE);
        write(&bent.join("b").join("top-b.md"), ROLE);
        std::fs::create_dir_all(bent.join("docs").join("deep"))
            .unwrap_or_else(|error| panic!("{error}"));
        symlink("docs/deep", bent.join("a")).unwrap_or_else(|error| panic!("{error}"));
        symlink("../a/../b", bent.join(".hive").join("roles"))
            .unwrap_or_else(|error| panic!("{error}"));
        wanted_roles.insert(0, (true, "roles/deep-b.md".to_owned()));
        checkouts.push(bent);
    }

    let asked = Asked::default();
    let roots: Vec<Root> = checkouts.into_iter().map(Root::Repository).collect();
    let snapshot = load(&every(), &roots, &asked);
    let mut said: Vec<(String, Code)> = snapshot
        .problems()
        .iter()
        .map(|problem| {
            let file = Path::new(&problem.file).strip_prefix(&place).map_or_else(
                |_| problem.file.clone(),
                |below| below.display().to_string(),
            );
            (file.replace('\\', "/"), problem.code)
        })
        .collect();
    said.sort();
    wanted.sort();
    assert_eq!(said, wanted);
    // A link that leaves its checkout and a chain past the bound, which may hide where it leads,
    // are errors, at the top of `.hive/` and in a folder that a kind reads, under any name.
    for problem in snapshot.problems() {
        assert_eq!(
            problem.severity,
            hive_registry::problem::Severity::Error,
            "{problem}"
        );
    }
    let mut loaded = roles(&snapshot);
    loaded.sort();
    wanted_roles.sort();
    assert_eq!(loaded, wanted_roles);

    // Nothing was asked of a place outside the checkouts.
    for path in asked.every() {
        for out in &outside {
            assert!(!path.starts_with(compared(out)), "{}", path.display());
        }
    }
}
