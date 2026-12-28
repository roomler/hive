//! What is asked of another machine for the place of a session, where a link took the place of its folder or of what
//! the daemon finds by that: nothing.
//!
//! The node is played ([`Played`]), with its links and with the other machine. So a question is followed there as the
//! system follows it, and what comes to the other machine is counted, whoever asks.

use std::ffi::OsString;
use std::path::Component;
use std::sync::Arc;

use hive_core::clock::SimulatedClock;
use hive_core::id::{PersonId, ProjectId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use hive_registry::file::NotAFile;
use hive_registry::file::Root;
use hive_registry::kinds;
use hive_registry::registry::{Origin, Registry};
use hive_store::ingest::Home;

use super::super::super::door::testing::by_the_files;
use super::super::super::files::{self, Not, Stands as Held, Worktrees};
use super::super::super::world::node;
use super::*;
use crate::daemon::defined::Watching;
use crate::doctor::machine::managed_settings;

/// What stands at a path of a played node.
#[derive(Clone, Debug)]
enum Is {
    Folder,
    File(String),
    Link(PathBuf),
    /// A link that the system follows, and of which it says to nobody that it is one.
    Shut(PathBuf),
    /// A volume that is mounted in this folder, of which Windows says that it is a link.
    #[cfg(windows)]
    Volume,
}

/// The text of a volume that is mounted in a folder.
#[cfg(windows)]
const VOLUME: &str = r"\\?\Volume{0a1b2c3d-0000-0000-0000-100000000000}\";

/// A node that is played.
struct Played {
    stands: Mutex<BTreeMap<PathBuf, Is>>,
    /// The folder below which another machine is asked.
    away: PathBuf,
    /// The questions that came there.
    came: Mutex<Vec<String>>,
    /// What the files say of a path in the place of what stands there.
    looks: Mutex<Option<Looks>>,
}

/// What the files say from some moment on of what stands at one path, where it was another thing before.
#[derive(Clone)]
struct Looks {
    at: PathBuf,
    says: Result<Standing, io::ErrorKind>,
    /// Whether what is below it is asked through what it is by then.
    goes_on: bool,
}

/// The steps of a path, the next one last.
fn steps(path: &Path) -> Vec<OsString> {
    let mut steps = Vec::new();
    for step in path.components() {
        match (step, steps.last()) {
            // Windows takes the name before a `..` away by the text alone.
            (Component::ParentDir, Some(Component::Normal(_))) if cfg!(windows) => {
                steps.pop();
            }
            _ => steps.push(step),
        }
    }
    let steps = steps.iter().rev();
    steps.map(|step| step.as_os_str().to_owned()).collect()
}

impl Played {
    fn new(away: &Path) -> Self {
        Self {
            stands: Mutex::default(),
            away: away.to_owned(),
            came: Mutex::default(),
            looks: Mutex::default(),
        }
    }

    /// From now on the files say this of what stands at a path.
    fn looks(&self, looks: Looks) {
        *lock(&self.looks) = Some(looks);
    }

    fn puts(&self, at: &Path, is: Is) {
        let mut stands = lock(&self.stands);
        for above in at.ancestors().skip(1) {
            stands.entry(above.to_owned()).or_insert(Is::Folder);
        }
        stands.insert(at.to_owned(), is);
    }

    /// Puts a link to `to` in the place of what stands at `at`.
    fn turns(&self, at: &Path, to: &Path) {
        lock(&self.stands).retain(|one, _| !one.starts_with(at));
        self.puts(at, Is::Link(to.to_owned()));
    }

    /// Where a question for `path` comes to, and what stands there. A link at its last name is followed where the
    /// question `follows` it, and each link before that always is.
    fn reaches(&self, path: &Path, follows: bool) -> io::Result<(PathBuf, Is)> {
        let (mut at, mut is, mut rest) = (PathBuf::new(), Is::Folder, steps(path));
        while let Some(step) = rest.pop() {
            if step == ".." {
                at.pop();
                continue;
            }
            at.push(step);
            if at.starts_with(&self.away) {
                let came = format!("{} for {}", at.display(), path.display());
                lock(&self.came).push(came);
            }
            if at.file_name().is_none() {
                continue;
            }
            let there = lock(&self.stands).get(&at).cloned();
            is = there.ok_or(io::ErrorKind::NotFound)?;
            if let Is::Link(to) | Is::Shut(to) = &is
                && (follows || !rest.is_empty())
            {
                rest.extend(steps(to));
                at.pop();
                is = Is::Folder;
            }
        }
        Ok((at, is))
    }

    /// The questions that came to the other machine since this was called last.
    fn came(&self) -> Vec<String> {
        std::mem::take(&mut *lock(&self.came))
    }
}

fn stamp_of(text: &str) -> Stamp {
    Stamp {
        len: u64::try_from(text.len()).expect("a length"),
        modified: None,
        identity: None,
    }
}

impl Played {
    /// What stands in a folder, each link in it by where it leads where the question `follows` it, and otherwise as a
    /// link.
    fn lists(&self, folder: &Path, follows: bool) -> io::Result<Vec<Item>> {
        let (at, _) = match self.reaches(folder, true) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            reached => reached?,
        };
        let stands = lock(&self.stands).clone();
        let below = stands.keys().filter(|one| one.parent() == Some(&at));
        let item = |one: &PathBuf| {
            let is = self.reaches(one, follows).map(|(_, is)| is);
            let name = one.file_name().unwrap_or_default();
            Item {
                name: name.to_string_lossy().into_owned(),
                lossy: name.to_str().is_none(),
                link: matches!(is, Ok(Is::Link(_))),
                folder: matches!(is, Ok(Is::Folder)),
                stamp: match is {
                    Ok(Is::File(text)) => Some(stamp_of(&text)),
                    _ => None,
                },
            }
        };
        Ok(below.map(item).collect())
    }
}

impl Files for Played {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.lists(folder, true)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.lists(folder, false)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        match self.reaches(file, true) {
            Ok((_, Is::File(text))) => Ok(Some(stamp_of(&text))),
            _ => Ok(None),
        }
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        match self.reaches(file, true)? {
            (_, Is::File(text)) => Ok(text.into_bytes()),
            _ => Err(NotAFile::error()),
        }
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        match self.reaches(file, false)? {
            (_, Is::File(text)) => Ok(text.into_bytes()),
            _ => Err(NotAFile::error()),
        }
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.reaches(path, true).map(|(at, _)| at)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let mut path = path.to_owned();
        if let Some(looks) = &*lock(&self.looks) {
            match (path.strip_prefix(&looks.at).ok(), &looks.says) {
                (Some(below), says) if below.as_os_str().is_empty() => {
                    return says.clone().map_err(io::Error::from);
                }
                (Some(_), Err(kind)) if looks.goes_on => return Err((*kind).into()),
                (Some(_), Ok(Standing::File(_))) if looks.goes_on => {
                    return Err(io::ErrorKind::NotFound.into());
                }
                (Some(below), Ok(Standing::Link(to))) if looks.goes_on => path = to.join(below),
                _ => {}
            }
        }
        match self.reaches(&path, false)?.1 {
            Is::Folder => Ok(Standing::Folder),
            #[cfg(windows)]
            Is::Volume => Ok(Standing::Link(VOLUME.into())),
            // Windows does not read the text of a link there.
            Is::Link(_) if is_below_wsl(&path) => Err(io::Error::other("it cannot be accessed")),
            Is::File(text) => Ok(Standing::File(stamp_of(&text))),
            Is::Link(to) => Ok(Standing::Link(to)),
            Is::Shut(_) => Err(io::ErrorKind::PermissionDenied.into()),
        }
    }
}

impl Resolve for Played {
    fn system(&self) -> System {
        System::here()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let reached = self.reaches(Path::new(folder.as_str()), true);
        Resolution {
            resolved: reached.ok().and_then(|(at, _)| folder_of(&at)),
            ..Resolution::default()
        }
    }

    /// As the disk of a node says it: the text of a link is Unicode, or nobody knows what stands there.
    fn stands(&self, path: &str) -> Stands {
        match self.reaches(Path::new(path), path.starts_with(WSL)) {
            Ok((_, Is::Folder)) => Stands::Folder,
            #[cfg(windows)]
            Ok((_, Is::Volume)) => Stands::Link(VOLUME.to_owned()),
            Ok((_, Is::File(_))) => Stands::File,
            Ok((_, Is::Link(to))) => to
                .to_str()
                .map_or(Stands::Other, |text| Stands::Link(text.to_owned())),
            Ok((_, Is::Shut(_))) => Stands::Other,
            Err(_) => Stands::Nothing,
        }
    }
}

/// Whether a path lies below a distribution of WSL. [`WSL`] is the start of a text, and no path by itself.
fn is_below_wsl(path: &Path) -> bool {
    path.to_string_lossy().starts_with(WSL)
}

/// A path of this node, by its names.
fn here(path: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    below(Path::new(root), path)
}

fn below(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_owned(), |at, name| at.join(name))
}

/// A folder of a third machine.
fn birch() -> PathBuf {
    let birch = if cfg!(windows) {
        r"\\birch\work"
    } else {
        "/net/birch"
    };
    PathBuf::from(birch)
}

/// A folder of another machine.
fn cedar() -> PathBuf {
    let cedar = if cfg!(windows) {
        r"\\cedar\work"
    } else {
        "/net/cedar"
    };
    PathBuf::from(cedar)
}

/// A name that is no Unicode.
fn no_unicode() -> OsString {
    #[cfg(unix)]
    let name = std::os::unix::ffi::OsStringExt::from_vec(vec![b'x', 0xff]);
    #[cfg(windows)]
    let name = std::os::windows::ffi::OsStringExt::from_wide(&[0x78, 0xd800]);
    name
}

/// The daemon of a home over the played node, from its start.
fn starts(node_of: &Arc<Played>) -> Watching {
    starts_at(
        &here("hive"),
        node_of,
        Arc::clone(node_of) as Arc<dyn Resolve>,
    )
}

/// The same for the home `home`, by what `places` says of the folders.
fn starts_at(home: &Path, node_of: &Arc<Played>, places: Arc<dyn Resolve>) -> Watching {
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    let ids = Home {
        node: node(),
        person: PersonId::new(at, [0x12; RANDOM_BYTES]),
        unfiled: ProjectId::new(at, [0x13; RANDOM_BYTES]),
    };
    let clock = Arc::new(SimulatedClock::new(at));
    let files = Arc::clone(node_of) as Arc<dyn Files>;
    Watching::load(home, ids, clock, files, places, None)
}

/// The place of a session in `folder` of the checkout `checkout`, as the log has it, where the main checkout is `main`.
fn place_in(folder: &Path, checkout: &Path, main: &Path) -> Place {
    let of = |path: &Path| folder_of(path).expect("a folder");
    let folder = of(folder);
    Place {
        node: node(),
        key: folder.as_str().to_owned(),
        workspace: folder.workspace(node()),
        folder,
        resolved: true,
        checkout: Some(of(checkout)),
        repository: Some(of(&main.join(".git"))),
    }
}

/// The same on this node, where it is the checkout of [`node_with_checkouts`].
fn place_of(folder: &Path, checkout: &Path) -> Place {
    place_in(folder, checkout, &here("work/shop"))
}

/// The checkouts of the node: one, a worktree of it beside it and another one in it, with a project at the top of
/// each and one below that.
fn node_with_checkouts() -> Arc<Played> {
    checkouts_in(&here("work"), &cedar())
}

/// The same with the checkouts in `work`, on a node on which another machine is asked below `away`.
fn checkouts_in(work: &Path, away: &Path) -> Arc<Played> {
    let played = Played::new(away);
    let declares = |folder: PathBuf, n: u8| {
        let text =
            format!("id = \"019af463-8f9b-700{n}-8203-040506070809\"\nname = \"shop-{n}\"\n");
        played.puts(&below(&folder, ".hive/project.toml"), Is::File(text));
    };
    for top in ["shop", "tree", "shop/trees/one"] {
        declares(below(work, top), 1);
        declares(below(&below(work, top), "apps/api"), 2);
        let git = if top == "shop" {
            Is::Folder
        } else {
            Is::File("gitdir: elsewhere\n".to_owned())
        };
        played.puts(&below(work, top).join(".git"), git);
    }
    // On the other machine there is a project wherever a link may lead.
    for folder in [away.join("far"), away.join(no_unicode())] {
        for path in ["apps/api", "api", "trees/one/apps/api"] {
            declares(below(&folder, path), 3);
        }
        declares(folder, 3);
    }
    played.puts(&here("hive"), Is::Folder);
    Arc::new(played)
}

/// A pull, or a session, puts a link to another machine in the place of the folder of a session, of one above it, or
/// of the main checkout. The daemon asks for that place at each call of a worker, and none of the questions comes to
/// the other machine: whether the link leads there itself or by a link of the person, whether its text is Unicode or
/// not, while the daemon runs and after a start. The work is held by the checkouts of its place, as where the folder
/// is gone.
#[test]
fn no_question_for_a_place_comes_to_another_machine_by_a_link() {
    let links = [
        ("work/shop", "work/shop/apps/api", "work/shop/apps/api"),
        ("work/shop", "work/shop/apps/api", "work/shop/apps"),
        ("work/shop", "work/shop/apps/api", "work/shop"),
        ("work/tree", "work/tree/apps/api", "work/tree/apps/api"),
        ("work/tree", "work/tree/apps/api", "work/tree"),
        (
            "work/shop/trees/one",
            "work/shop/trees/one/apps/api",
            "work/shop/trees/one",
        ),
        ("work/tree", "work/tree/apps/api", "work/shop"),
    ];
    for end in [cedar().join("far"), cedar().join(no_unicode())] {
        for (checkout, folder, link) in links {
            for by_the_person in [false, true] {
                let case = format!(
                    "{link} for {folder}, to {}, by a link of the person {by_the_person}",
                    end.display()
                );
                let node = node_with_checkouts();
                let place = place_of(&here(folder), &here(checkout));
                let running = starts(&node);
                let grounds = running.grounds(None);
                assert!(grounds.stands(Some(&place)).own.is_some(), "{case}");

                let to = if by_the_person {
                    let own = here("mine/far");
                    node.puts(&own, Is::Link(end.clone()));
                    own
                } else {
                    end.clone()
                };
                node.turns(&here(link), &to);
                let started = starts(&node);
                for (when, grounds) in [("runs", grounds), ("started", started.grounds(None))] {
                    node.came();
                    grounds.met(&place);
                    let stands = grounds.stands(Some(&place));
                    grounds.types(Some(&place), Some(&here("mine/config")));
                    let came = node.came();
                    assert!(came.is_empty(), "{case}, {when}: {came:?}: {RULES}");
                    let Some(Origin::Root(Root::Repository(own))) = stands.own else {
                        panic!("the work has a checkout: {case}, {when}: {RULES}");
                    };
                    assert!(own.starts_with(here(checkout)), "{case}, {when}: {RULES}");
                }

                // The files as they are come there, so the node tells it.
                let registry = Mutex::new(Registry::new(kinds::every(), &here("hive")));
                let home = here("hive");
                let not = Not {
                    home: &home,
                    person: None,
                };
                let of = (Some(&place), &Worktrees::default());
                files::stands(&registry, &*node, not, of, &mut || {}, &by_the_files);
                assert!(!node.came().is_empty(), "the premise: {case}");
            }
        }
    }
}

/// What the files of a place say of the work in it, in words that two readings can be compared by.
fn said_of(stands: &Held) -> String {
    let roots: Vec<_> = stands.roots.iter().map(|near| &near.root).collect();
    let project = "019af463-8f9b-7002-8203-040506070809"
        .parse()
        .expect("an id");
    format!(
        "own {:?}, roots {roots:?}, mains {:?}, alone {}, nowhere {}, of the registry {:?}, ways {:?}",
        stands.own,
        stands.mains,
        stands.alone,
        stands.is_nowhere,
        stands.snapshot.roots(),
        stands.ways(project, None),
    )
}

/// The checkouts lie in the first folder, and below the second one the person mounted a share, which no text tells.
fn mounted() -> Vec<(PathBuf, PathBuf)> {
    if cfg!(windows) {
        let of = |work: &str, away: &str| (PathBuf::from(work), PathBuf::from(away));
        vec![
            of(r"C:\work", r"Z:\"),
            of(r"\\wsl.localhost\one\work", r"\\wsl.localhost\one\mnt\nas"),
        ]
    } else {
        vec![(here("work"), here("mnt/nas"))]
    }
}

/// A pull puts a link in the place of the folder of a session, or of one above it. Behind that nothing is asked, also
/// where its text says that it leads to a place of this node, and the work is held just as where the folder is gone.
/// A link of the person there is followed.
#[test]
fn a_link_of_a_repository_is_as_a_folder_that_is_gone() {
    let links = [
        ("shop", "shop/apps/api", "shop/apps/api", true),
        ("shop", "shop/apps/api", "shop/apps", true),
        ("shop", "shop/apps/api", "shop", false),
        ("tree", "tree/apps/api", "tree/apps/api", true),
        ("tree", "tree/apps/api", "tree", false),
        (
            "shop/trees/one",
            "shop/trees/one/apps/api",
            "shop/trees/one",
            true,
        ),
        ("tree", "tree/apps/api", "shop", false),
    ];
    for (work, away) in mounted() {
        for (checkout, folder, link, of_a_repository) in links {
            for end in [away.join("far"), away.join(no_unicode())] {
                for by_the_person in [false, true] {
                    let case = format!(
                        "{} for {folder}, to {}, by a link of the person {by_the_person}",
                        below(&work, link).display(),
                        end.display()
                    );
                    let at = |path: &str| below(&work, path);
                    let place = place_in(&at(folder), &at(checkout), &at("shop"));
                    // Two nodes, each with a daemon that knows the place already.
                    let [linked, gone] = [(); 2].map(|()| {
                        let node = checkouts_in(&work, &away);
                        let runs = starts(&node).grounds(None);
                        assert!(runs.stands(Some(&place)).own.is_some(), "{case}");
                        (node, runs)
                    });
                    let own = work.with_file_name("own").join("far");
                    linked.0.puts(&own, Is::Link(end.clone()));
                    linked
                        .0
                        .turns(&at(link), if by_the_person { &own } else { &end });
                    lock(&gone.0.stands).retain(|one, _| !one.starts_with(at(link)));

                    let started = [&linked.0, &gone.0].map(|node| starts(node).grounds(None));
                    let [linked_later, gone_later] = started;
                    for (when, by_link, by_none) in [
                        ("runs", &linked.1, &gone.1),
                        ("started", &linked_later, &gone_later),
                    ] {
                        linked.0.came();
                        let stands = by_link.stands(Some(&place));
                        by_link.types(Some(&place), Some(&here("own/config")));
                        let came = linked.0.came();
                        assert_eq!(
                            came.is_empty(),
                            of_a_repository,
                            "{case}, {when}: {came:?}: {RULES}"
                        );
                        if of_a_repository {
                            let gone = said_of(&by_none.stands(Some(&place)));
                            assert_eq!(said_of(&stands), gone, "{case}, {when}: {RULES}");
                        }
                    }
                }
            }
        }
    }
}

/// A link of a repository may be another thing at the next look, as while a branch is switched, or that look gives no
/// answer, and so may each folder on the way to it. Its text was read by then, and nobody follows it, whichever of them
/// it is and whatever the look says: nothing comes to where it led, neither now nor by a later scan, which would ask a
/// checkout there that became a root.
#[test]
fn a_link_is_not_followed_where_any_name_on_its_way_is_another_thing_at_the_next_look() {
    use io::ErrorKind::{NotConnected, NotFound, Other, PermissionDenied, TimedOut};
    let links = [
        "shop/apps/api",
        "shop/apps",
        "shop/trees/one/apps/api",
        "shop/trees/one",
    ];
    for (work, away) in mounted() {
        let errors = [NotFound, PermissionDenied, TimedOut, NotConnected, Other].map(Err);
        let mut answers = Vec::from(errors);
        answers.extend([
            Ok(Standing::Folder),
            Ok(Standing::File(stamp_of("a file"))),
            Ok(Standing::Link(work.with_file_name("own"))),
            Ok(Standing::Link(away.join("far"))),
        ]);
        let is_wsl = is_below_wsl(&work);
        // A volume is mounted below no distribution.
        #[cfg(windows)]
        if !is_wsl {
            answers.push(Ok(Standing::Link(VOLUME.into())));
        }
        for (link, end) in links
            .iter()
            .flat_map(|link| [(link, away.join("far")), (link, away.join(no_unicode()))])
        {
            let link = below(&work, link);
            // The root is no name on the way.
            let names = link.ancestors().filter(|at| at.parent().is_some());
            for (at, says) in names.flat_map(|at| answers.iter().map(move |says| (at, says))) {
                for goes_on in [false, true] {
                    // What no look tells (the module doc). Below WSL this one is the first, and it finds no link.
                    let is_untold = match says {
                        Ok(Standing::Folder) => is_wsl && at == link,
                        Ok(Standing::File(_)) if at == link => is_wsl || end.to_str().is_none(),
                        Ok(Standing::File(_)) => is_wsl && goes_on,
                        Err(kind) => is_wsl && *kind == NotFound,
                        Ok(Standing::Link(_)) => false,
                    };
                    if is_untold {
                        continue;
                    }
                    let case = format!(
                        "{} to {}, {} is {says:?}, and below it {goes_on}",
                        link.display(),
                        end.display(),
                        at.display()
                    );
                    let node = checkouts_in(&work, &away);
                    node.turns(&link, &end);
                    let looks = Looks {
                        at: at.to_owned(),
                        says: says.clone(),
                        goes_on,
                    };
                    node.looks(looks.clone());
                    let near = Near::new((&*node, &*node), None, (Whose::default(), None), []);
                    let said = near.canonical(&link).map_err(|error| error.kind());
                    assert_eq!(said, Err(Other), "{case}: {RULES}");
                    let came = node.came();
                    assert!(came.is_empty(), "{case}: {came:?}: {RULES}");
                    // The daemon that asks so takes a while to play. A link before the repository would be one of the
                    // person, which it follows, and below WSL a scan has questions of its own.
                    let is_away = *says == Ok(Standing::Link(away.join("far")));
                    if goes_on || is_away || is_wsl || end.to_str().is_none() {
                        continue;
                    }
                    let node = checkouts_in(&work, &away);
                    let mut watching = starts(&node);
                    let grounds = watching.grounds(None);
                    let shop = work.join("shop");
                    let place = place_in(&below(&link, "x"), &shop, &shop);
                    let before = grounds.stands(Some(&place));
                    node.turns(&link, &end);
                    node.looks(looks);
                    grounds.stands(Some(&place));
                    *lock(&node.looks) = None;
                    let stands = grounds.stands(Some(&place));
                    assert_eq!(stands.own, before.own, "{case}: {RULES}");
                    let _ = watching.scan();
                    let snapshot = grounds.stands(None).snapshot;
                    let mut roots = snapshot.roots().iter();
                    let is_known = |root: &Root| before.snapshot.roots().contains(root);
                    assert!(
                        roots.all(is_known),
                        "{case}: {:?}: {RULES}",
                        snapshot.roots()
                    );
                    let came = node.came();
                    assert!(came.is_empty(), "{case}: {came:?}: {RULES}");
                }
            }
        }
    }
}

/// What is no link, no folder and no plain file, as a pipe, is asked for all the same, so whoever reads it hears what it
/// is.
#[test]
fn what_is_neither_a_link_nor_a_plain_file_is_asked_for() {
    let node = Played::new(&cedar());
    let (pipe, text) = (here("work/pipe"), "of a pipe");
    node.puts(&here("data/end"), Is::File(text.to_owned()));
    // The node says of it neither that it is a folder nor a file nor a link.
    node.puts(&pipe, Is::Shut(here("data/end")));
    node.looks(Looks {
        at: pipe.clone(),
        says: Ok(Standing::File(stamp_of(text))),
        goes_on: false,
    });
    let near = Near::new((&node, &node), None, (Whose::default(), None), []);
    let read = near.read(&pipe).map_err(|error| error.kind());
    assert_eq!(read, Ok(text.as_bytes().to_vec()), "{RULES}");
}

/// Below a distribution of WSL Windows says of no link that it is one. A plain folder of a repository there is none, so
/// the project files in it are read. A link of a repository is told from the one of the person before it.
#[cfg(windows)]
#[test]
fn what_a_repository_below_wsl_holds_is_told_by_its_own_name() {
    let (work, away) = mounted().remove(1);
    let node = checkouts_in(&work, &away);
    let shop = work.join("shop");
    // The person has a link to their work, and goes through it to a link of the repository.
    let mine = work.with_file_name("mine");
    node.puts(&mine, Is::Link(work.clone()));
    node.puts(&shop.join("by"), Is::Link(away.join("far")));
    let near = Near::new((&*node, &*node), None, (Whose::default(), None), []);
    assert_eq!(
        near.canonical(&mine.join("shop")).ok(),
        Some(shop.clone()),
        "{RULES}"
    );
    let said = near
        .canonical(&below(&mine, "shop/by"))
        .map_err(|error| error.kind());
    assert_eq!(said, Err(io::ErrorKind::Other), "{RULES}");
    let came = node.came();
    assert!(came.is_empty(), "{came:?}: {RULES}");
    let api = below(&shop, "apps/api");
    let stands = starts(&node)
        .grounds(None)
        .stands(Some(&place_in(&api, &shop, &shop)));
    assert_eq!(
        stands.own,
        Some(Origin::Root(Root::Repository(api))),
        "{RULES}"
    );
}

/// The person may keep their own folder as a repository, and the one of their configuration, which they wrote
/// themselves. A link in these is followed as before, also through another repository of theirs. One in a repository
/// below their folder is none of theirs, and neither is one where nobody knows whether a repository keeps the folder.
#[test]
fn a_link_of_the_person_is_followed_whatever_they_keep_as_a_repository() {
    let node = Played::new(&cedar());
    let (mine, data, dots) = (here("mine"), here("data"), here("mine/dots"));
    for kept in [&mine, &mine.join("config"), &dots, &mine.join("shop")] {
        node.puts(&kept.join(".git"), Is::Folder);
    }
    node.puts(&mine.join("odd/.git"), Is::Shut(data.clone()));
    let text = "of the person";
    node.puts(&data.join("a.md"), Is::File(text.to_owned()));
    let odd = data.join(no_unicode());
    node.puts(&odd, Is::File(text.to_owned()));
    let by_dots = dots.join("types");
    for (link, to) in [
        ("dots/types", &data),
        ("dots/a.md", &odd),
        ("work", &data),
        ("shop/work", &data),
        ("odd/work", &data),
        ("config/types", &by_dots),
        ("config/b", &odd),
        ("config/c", &dots.join("a.md")),
        ("shop/b", &odd),
    ] {
        node.puts(&below(&mine, link), Is::Link(to.clone()));
    }
    let by = (Whose::of(Some(mine.clone())), Some(mine.as_path()));
    let config = mine.join("config");
    let near = Near::new((&node, &node), None, by, [config.as_path()]);
    for (path, is_followed) in [
        ("work/a.md", true),
        ("shop/work/a.md", false),
        ("odd/work/a.md", false),
        ("config/types/a.md", true),
        // By a text that is no Unicode.
        ("config/b", true),
        ("config/c", true),
        ("shop/b", false),
    ] {
        let read = near.read(&below(&mine, path)).map_err(|error| error.kind());
        assert_eq!(read.is_ok(), is_followed, "{path}: {read:?}: {RULES}");
        assert_ne!(read, Err(io::ErrorKind::NotFound), "{path}: {RULES}");
    }
}

/// A repository may keep its project file behind links of its own that stay within the folder of the project. The
/// registry walks these name by name and reads where they end, so the project is known as where the file stands there
/// itself.
#[test]
fn a_link_within_a_project_leads_to_its_file() {
    let said = [false, true].map(|is_linked| {
        let node = checkouts_in(&here("work"), &cedar());
        for top in ["shop", "tree"].map(|top| here("work").join(top)) {
            let api = below(&top, "apps/api");
            node.puts(&api.join("conf"), Is::Folder);
            if is_linked {
                let definitions = api.join(".hive");
                let text = node.read(&definitions.join("project.toml"));
                let text = String::from_utf8(text.expect("a file")).expect("a text");
                node.puts(&below(&api, "conf/of/api.toml"), Is::File(text));
                node.turns(&definitions, &Path::new("conf").join("hive"));
                let to = Path::new("..").join("of").join("api.toml");
                node.puts(&below(&api, "conf/hive/project.toml"), Is::Link(to));
            }
        }
        let (shop, tree) = (here("work/shop"), here("work/tree"));
        let place = place_in(&below(&tree, "apps/api"), &tree, &shop);
        said_of(&starts(&node).grounds(None).stands(Some(&place)))
    });
    assert!(said[0].contains("waits: None"), "{}", said[0]);
    assert_eq!(said[1], said[0], "{RULES}");
}

/// The daemon knows which folders are the person's own: theirs, the one of their configuration and those of an
/// organisation, each of which is kept as a repository here. They moved their checkouts and left a link.
#[test]
fn the_daemon_follows_the_links_in_the_folders_of_the_person() {
    let (mine, moved) = (here("mine"), here("data/code"));
    let node = checkouts_in(&moved, &cedar());
    node.puts(&mine.join(".git"), Is::Folder);
    node.puts(&mine.join("code"), Is::Link(moved.clone()));
    let config = mine.join("config");
    let managed = managed_settings(System::here(), &|name| std::env::var_os(name));
    let managed = managed.iter().filter_map(|file| file.parent());
    let managed: Vec<PathBuf> = managed.map(|folder| folder.join(".claude")).collect();
    assert!(!managed.is_empty(), "this system has such a folder");
    for folder in managed.iter().chain([&config]) {
        node.puts(&folder.join(".git"), Is::Folder);
        node.puts(&folder.join("agents"), Is::Link(here("data/types")));
    }
    let text = "---\nname: smith\ndescription: Of a test.\nmodel: opus\n---\n";
    node.puts(&here("data/types/smith.md"), Is::File(text.to_owned()));

    let shop = mine.join("code").join("shop");
    let place = place_in(&below(&shop, "apps/api"), &shop, &shop);
    let grounds = starts(&node).grounds(Some(mine));
    let own = below(&moved, "shop/apps/api");
    let stands = grounds.stands(Some(&place));
    assert_eq!(
        stands.own,
        Some(Origin::Root(Root::Repository(own))),
        "{RULES}"
    );
    let types = grounds.types(Some(&place), Some(&config));
    assert_eq!(types.unread(), 0, "{RULES}");
}

/// The home may be a link that the person keeps in a repository. It is the home all the same, and no project.
#[test]
fn a_home_behind_a_link_in_a_repository_is_no_checkout() {
    let node = Arc::new(Played::new(&cedar()));
    let (home, data) = (here("kept/state"), here("data"));
    node.puts(&here("kept/.git"), Is::Folder);
    node.puts(&home, Is::Link(data.join(".hive")));
    let text = "id = \"019af463-8f9b-7001-8203-040506070809\"\nname = \"shop\"\n";
    node.puts(
        &below(&data, ".hive/project.toml"),
        Is::File(text.to_owned()),
    );
    node.puts(&data.join("web"), Is::Folder);
    let place = Place {
        checkout: None,
        repository: None,
        ..place_of(&data.join("web"), &data)
    };
    let stands = starts_at(&home, &node, Arc::clone(&node) as Arc<dyn Resolve>);
    let own = stands.grounds(None).stands(Some(&place)).own;
    assert_eq!(own, None, "{RULES}");

    // Nor is it a main checkout that is read as a session starts in a worktree of what is around it.
    let tree = here("work/tree");
    node.puts(&data.join(".git"), Is::Folder);
    node.puts(
        &tree.join(".git"),
        Is::File("gitdir: elsewhere\n".to_owned()),
    );
    let declared = below(&tree, ".hive/project.toml");
    node.puts(&declared, Is::File(text.to_owned()));
    let places = OfMain(Arc::clone(&node), data.join(".git"));
    let roots = roots_once_begun(&starts_at(&home, &node, Arc::new(places)), None, &tree);
    assert!(roots.contains(&Root::Repository(tree)), "{roots:?}");
    assert!(
        !roots.contains(&Root::Repository(data)),
        "{roots:?}: {RULES}"
    );
}

/// A node on which git names this repository for each folder.
struct OfMain(Arc<Played>, PathBuf);

impl Resolve for OfMain {
    fn system(&self) -> System {
        self.0.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        Resolution {
            checkout: Some(folder.clone()),
            repository: folder_of(&self.1),
            ..self.0.resolve(folder)
        }
    }

    fn stands(&self, path: &str) -> Stands {
        self.0.stands(path)
    }
}

/// The roots of the registry once a session of the person began in `tree`.
fn roots_once_begun(watching: &Watching, person: Option<&Path>, tree: &Path) -> Vec<Root> {
    let tree = folder_of(tree).expect("a folder");
    let _ = watching.checkouts(person.map(Path::to_owned)).below(&tree);
    let stands = watching.grounds(None).stands(None);
    stands.snapshot.roots().to_vec()
}

/// A main checkout may lie on the machine of its worktree, and on that of the folder of the person. It is read there as
/// a session starts and as the files of its place are read, and on no other machine.
#[test]
fn a_main_checkout_is_read_on_the_machine_of_its_worktree_or_of_the_person() {
    let share = cedar();
    for (tree, mine, is_read) in [
        (share.join("tree"), here("mine"), true),
        (here("work/tree"), share.join("mine"), true),
        (here("work/tree"), here("mine"), false),
    ] {
        let case = format!("{} for {}", tree.display(), mine.display());
        let node = checkouts_in(&share, &if is_read { birch() } else { share.clone() });
        for file in [".git", ".hive/project.toml"] {
            let text = node.read(&below(&share, "tree").join(file));
            let text = String::from_utf8(text.expect("a file")).expect("a text");
            node.puts(&below(&tree, file), Is::File(text));
        }
        node.came();
        let main = share.join("shop");
        let begins = || {
            let places = OfMain(Arc::clone(&node), main.join(".git"));
            starts_at(&here("hive"), &node, Arc::new(places))
        };
        let of_main = Root::Repository(main.clone());
        let roots = roots_once_begun(&begins(), Some(&mine), &tree);
        assert_eq!(
            roots.contains(&of_main),
            is_read,
            "{case}: {roots:?}: {RULES}"
        );
        let grounds = begins().grounds(Some(mine));
        let mains = grounds.stands(Some(&place_in(&tree, &tree, &main))).mains;
        let of_main = Origin::Root(of_main);
        assert_eq!(
            mains.contains(&of_main),
            is_read,
            "{case}: {mains:?}: {RULES}"
        );
        let came = node.came();
        assert!(came.is_empty(), "{case}: {came:?}: {RULES}");
    }
}

/// As a session starts in a worktree its main checkout is read first. Where the way to that one leads through a link of
/// the person it is followed, and one of a repository is not.
#[test]
fn a_main_checkout_behind_a_link_of_a_repository_is_not_read_for_a_session() {
    let mine = here("mine");
    for (kept, is_read) in [("mine/.git", true), ("mine/apps/.git", false)] {
        let node = checkouts_in(&here("work"), &cedar());
        node.puts(&here(kept), Is::Folder);
        let main = here("mine/apps/main");
        node.puts(&main, Is::Link(here("work/shop")));
        let places = Arc::new(OfMain(Arc::clone(&node), main.join(".git")));
        let watching = starts_at(&here("hive"), &node, places);
        let roots = roots_once_begun(&watching, Some(&mine), &here("work/tree"));
        let of = |path: &str| Root::Repository(here(path));
        assert!(roots.contains(&of("work/tree")), "{roots:?}");
        assert_eq!(
            roots.contains(&of("work/shop")),
            is_read,
            "{kept}: {roots:?}: {RULES}"
        );
    }
}

/// Below an automounted folder each name is a machine, and the one of a mark is none that anybody named.
#[cfg(unix)]
#[test]
fn a_mark_of_a_repository_is_asked_of_no_machine_of_its_name() {
    let node = Played::new(&here("net/.git"));
    let shop = here("net/cedar/shop");
    node.puts(&here("net/cedar/moved/web"), Is::Folder);
    node.puts(&shop.join("web"), Is::Link("../moved/web".into()));
    let by = (Whose::default(), None);
    let near = Near::new((&node, &node), Some(&place_of(&shop, &shop)), by, []);
    let leads = near.canonical(&shop.join("web")).ok();
    assert_eq!(leads, Some(here("net/cedar/moved/web")), "{RULES}");
    // So it is where the folder of the person is such a machine, and a repository.
    let mine = here("net/cedar");
    node.puts(&mine.join(".git"), Is::Folder);
    node.puts(&mine.join("web"), Is::Link("moved/web".into()));
    let by = (Whose::of(Some(mine.clone())), Some(mine.as_path()));
    let near = Near::new((&node, &node), None, by, []);
    let leads = near.canonical(&mine.join("web")).ok();
    assert_eq!(leads, Some(here("net/cedar/moved/web")), "{RULES}");
    let came = node.came();
    assert!(came.is_empty(), "{came:?}: {RULES}");
}

/// A volume of this node that is mounted in a folder of a repository is no link, whatever Windows says of it.
#[cfg(windows)]
#[test]
fn a_volume_that_is_mounted_in_a_repository_is_a_folder_of_it() {
    let node = checkouts_in(&here("work"), &cedar());
    let data = here("work/shop/data");
    node.puts(&data.join("a.md"), Is::File("of a volume".to_owned()));
    node.puts(&data, Is::Volume);
    let near = Near::new((&*node, &*node), None, (Whose::default(), None), []);
    assert_eq!(near.canonical(&data).ok(), Some(data.clone()), "{RULES}");
    assert!(near.read(&data.join("a.md")).is_ok(), "{RULES}");
}

/// A link of the person whose text is no Unicode is followed on this node. Each link behind it is judged too, and
/// nobody knows what is behind something of which the system does not say what it is.
#[test]
fn a_link_whose_text_is_no_unicode_is_followed_on_this_node_alone() {
    let node = Played::new(&cedar());
    let text = "of the person";
    let (own, beyond) = (here("mine").join(no_unicode()), here("data"));
    for file in [own.join("a.md"), beyond.join("b.md"), cedar().join("c.md")] {
        node.puts(&file, Is::File(text.to_owned()));
    }
    let link = |name: &str, to: PathBuf| node.puts(&here("mine/config").join(name), Is::Link(to));
    link("folder", own.clone());
    link("file", own.join("a.md"));
    node.puts(&own.join("on"), Is::Link(beyond.join("b.md")));
    link("chain", own.join("on"));
    // The way of this one comes to one link twice.
    node.puts(&own.join("by"), Is::Link(beyond.clone()));
    node.puts(&beyond.join("round"), Is::Link(own.join("by/b.md")));
    link("twice", own.join("by/round"));
    node.puts(&own.join("away"), Is::Link(cedar().join("c.md")));
    link("away", own.join("away"));
    link("gone", own.join("gone"));
    node.puts(&own.join("shut"), Is::Shut(cedar()));
    link("shut", own.join("shut/c.md"));
    let near = Near::new((&node, &node), None, (Whose::default(), None), []);
    let read = |name: &str| {
        near.read(&here("mine/config").join(name))
            .map_err(|error| error.kind())
    };

    for name in ["file", "chain", "twice"] {
        assert_eq!(read(name), Ok(text.as_bytes().to_vec()), "{name}: {RULES}");
    }
    assert_eq!(near.canonical(&here("mine/config/folder")).ok(), Some(own));
    assert_eq!(read("gone"), Err(io::ErrorKind::NotFound), "{RULES}");
    let came = node.came();
    assert!(came.is_empty(), "{came:?}: {RULES}");

    for name in ["away", "shut"] {
        let refused = read(name).expect_err("nothing is read there");
        assert_ne!(refused, io::ErrorKind::NotFound, "{name}: {RULES}");
        let came = node.came();
        assert!(came.is_empty(), "{name}: {came:?}: {RULES}");
    }
}

/// Windows follows a link on a share by its text, or the server does by its own drives. So where that text is no
/// Unicode nobody can tell where one leads that does not begin at its own folder.
#[cfg(windows)]
#[test]
fn a_link_on_a_share_whose_text_is_no_unicode_is_followed_beside_itself_alone() {
    let node = Played::new(Path::new(r"\\birch\work"));
    let shop = cedar().join("shop");
    for folder in [cedar().join(no_unicode()), node.away.join(no_unicode())] {
        node.puts(&folder, Is::Folder);
    }
    node.puts(
        &shop.join("beside"),
        Is::Link(Path::new("..").join(no_unicode())),
    );
    node.puts(&shop.join("away"), Is::Link(node.away.join(no_unicode())));
    let place = place_of(&shop, &shop);
    let near = Near::new((&node, &node), Some(&place), (Whose::default(), None), []);
    let there = near.canonical(&shop.join("beside")).ok();
    assert_eq!(there, Some(cedar().join(no_unicode())), "{RULES}");
    assert!(near.canonical(&shop.join("away")).is_err(), "{RULES}");
    let came = node.came();
    assert!(came.is_empty(), "{came:?}: {RULES}");
}

/// The registry makes no path of the text of a device, and of none that is written whole where the link lies on a share.
/// It passes such a link by its name, and nothing below that name is asked for: neither what is there nor what is not.
#[cfg(windows)]
#[test]
fn nothing_is_asked_behind_a_link_of_whose_text_no_path_is_made() {
    let device = Path::new(r"\\?\GLOBALROOT\Device\Mup\birch\work");
    let share = Path::new(r"\\birch\work");
    for (shop, away) in [
        (here("work/shop"), device),
        (cedar().join("shop"), share),
        (cedar().join("shop"), device),
    ] {
        let node = Played::new(away);
        node.puts(&away.join(no_unicode()), Is::Folder);
        node.puts(&shop.join("kept"), Is::Folder);
        node.puts(&shop.join("mid"), Is::Link(away.to_owned()));
        let odd = shop.join(no_unicode());
        for (name, to) in [
            ("there", Path::new("..").join("mid").join(no_unicode())),
            ("gone", Path::new("..").join("mid").join("gone")),
            ("itself", Path::new("..").join("mid")),
            ("above", Path::new("..").join("mid").join("..").join("kept")),
        ] {
            node.puts(&odd.join(name), Is::Link(to));
            node.puts(
                &shop.join(name),
                Is::Link(Path::new(&no_unicode()).join(name)),
            );
        }
        let near = Near::new(
            (&node, &node),
            Some(&place_of(&shop, &shop)),
            (Whose::default(), None),
            [],
        );
        for name in ["there", "gone", "itself"] {
            let said = near
                .canonical(&shop.join(name))
                .map_err(|error| error.kind());
            assert_eq!(said, Err(io::ErrorKind::Other), "{name}, {away:?}: {RULES}");
        }
        // Windows takes the name before a `..` away by the text alone, so this way does not come to the link.
        let above = near.canonical(&shop.join("above")).ok();
        assert_eq!(above, Some(shop.join("kept")), "{away:?}: {RULES}");
        let came = node.came();
        assert!(came.is_empty(), "{away:?}: {came:?}: {RULES}");
        // With the plain files the same questions come there.
        assert!(
            Files::canonical(&node, &shop.join("there")).is_ok(),
            "{RULES}"
        );
        assert!(!node.came().is_empty(), "{RULES}");
    }
}
