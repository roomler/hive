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
use super::super::super::files::{self, Not, Worktrees};
use super::super::super::world::node;
use super::*;
use crate::daemon::defined::Watching;

/// What stands at a path of a played node.
#[derive(Clone, Debug)]
enum Is {
    Folder,
    File(String),
    Link(PathBuf),
    /// A link that the system follows, and of which it says to nobody that it is one.
    Shut(PathBuf),
}

/// A node that is played.
struct Played {
    stands: Mutex<BTreeMap<PathBuf, Is>>,
    /// The folder below which another machine is asked.
    away: PathBuf,
    /// The questions that came there.
    came: Mutex<Vec<String>>,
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
        }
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

impl Files for Played {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let (at, _) = match self.reaches(folder, true) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            reached => reached?,
        };
        let stands = lock(&self.stands).clone();
        let below = stands.keys().filter(|one| one.parent() == Some(&at));
        let item = |one: &PathBuf| {
            let is = self.reaches(one, true).map(|(_, is)| is);
            let name = one.file_name().unwrap_or_default();
            Item {
                name: name.to_string_lossy().into_owned(),
                lossy: name.to_str().is_none(),
                link: false,
                folder: matches!(is, Ok(Is::Folder)),
                stamp: match is {
                    Ok(Is::File(text)) => Some(stamp_of(&text)),
                    _ => None,
                },
            }
        };
        Ok(below.map(item).collect())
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
        match self.reaches(path, false)?.1 {
            Is::Folder => Ok(Standing::Folder),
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
        match self.reaches(Path::new(path), false) {
            Ok((_, Is::Folder)) => Stands::Folder,
            Ok((_, Is::File(_))) => Stands::File,
            Ok((_, Is::Link(to))) => to
                .to_str()
                .map_or(Stands::Other, |text| Stands::Link(text.to_owned())),
            Ok((_, Is::Shut(_))) => Stands::Other,
            Err(_) => Stands::Nothing,
        }
    }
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
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    let ids = Home {
        node: node(),
        person: PersonId::new(at, [0x12; RANDOM_BYTES]),
        unfiled: ProjectId::new(at, [0x13; RANDOM_BYTES]),
    };
    let clock = Arc::new(SimulatedClock::new(at));
    let files = Arc::clone(node_of) as Arc<dyn Files>;
    let places = Arc::clone(node_of) as Arc<dyn Resolve>;
    Watching::load(&here("hive"), ids, clock, files, places, None)
}

/// The place of a session in `folder` of the checkout `checkout`, as the log has it.
fn place_of(folder: &Path, checkout: &Path) -> Place {
    let of = |path: &Path| folder_of(path).expect("a folder");
    let folder = of(folder);
    Place {
        node: node(),
        key: folder.as_str().to_owned(),
        workspace: folder.workspace(node()),
        folder,
        resolved: true,
        checkout: Some(of(checkout)),
        repository: Some(of(&here("work/shop/.git"))),
    }
}

/// The checkouts of the node: one, a worktree of it beside it and another one in it, with a project at the top of
/// each and one below that.
fn node_with_checkouts() -> Arc<Played> {
    let played = Played::new(&cedar());
    let declares = |folder: PathBuf, n: u8| {
        let text =
            format!("id = \"019af463-8f9b-700{n}-8203-040506070809\"\nname = \"shop-{n}\"\n");
        played.puts(&below(&folder, ".hive/project.toml"), Is::File(text));
    };
    for top in ["work/shop", "work/tree", "work/shop/trees/one"] {
        declares(here(top), 1);
        declares(below(&here(top), "apps/api"), 2);
        let git = if top == "work/shop" {
            Is::Folder
        } else {
            Is::File("gitdir: elsewhere\n".to_owned())
        };
        played.puts(&here(top).join(".git"), git);
    }
    // On the other machine there is a project wherever a link may lead.
    for folder in [cedar().join("far"), cedar().join(no_unicode())] {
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
    let near = Near::new(&node, &node, None, []);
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
    let near = Near::new(&node, &node, Some(&place_of(&shop, &shop)), []);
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
        let near = Near::new(&node, &node, Some(&place_of(&shop, &shop)), []);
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
