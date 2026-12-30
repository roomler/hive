//! The checkouts of a session by the picture, held against the same search over the disk. No node of these tests has a folder
//! of a machine, and nobody waits for real time but by the bell of the picture.

use std::collections::BTreeSet;
use std::future::Future as _;
use std::io;
use std::sync::Condvar;
use std::time::Duration;

use hive_core::clock::SimulatedClock;
use hive_core::id::ProjectId;
use hive_core::place::Spelling;
use hive_registry::file::{Item, Stamp};
use hive_registry::version::SCAN_EVERY_MS;
use hive_store::ingest::Home as Ids;

use super::super::Watching;
use super::super::kept::tests::{at, id, ids};
use super::*;
use crate::daemon::picture::tests::{Bell, bell, is_at_rest, over};
use crate::daemon::picture::{AGAIN, EndsWith, LATELY, Person};

mod by_one;
mod on_the_hub;
mod spelled;
mod tried;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/defined/below.rs";

/// What stands at a path of a node.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Is {
    File(String),
    Link(PathBuf),
}

/// What the disk does with a question about a path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// It answers it once the test says so.
    Hangs,
    /// It ends it with an error.
    Fails(io::ErrorKind),
    /// It ends it with an error of which no rule of the picture knows anything.
    Errs,
}

/// From which question on the disk does something, and with which folders.
#[derive(Clone, Debug)]
struct Turn {
    /// How many questions about these folders it answers before.
    after: usize,
    /// How many it does it to, or each from then on.
    most: Option<usize>,
    folders: Vec<PathBuf>,
    does: Does,
}

impl Turn {
    fn is_of(&self, path: &Path) -> bool {
        self.folders.iter().any(|one| path.starts_with(one))
    }
}

/// A disk that holds what the test says.
#[derive(Default)]
struct Node {
    stands: Mutex<BTreeMap<PathBuf, Is>>,
    turn: Mutex<Option<Turn>>,
    turned: Condvar,
    asked: Mutex<Vec<PathBuf>>,
    /// The places that lie elsewhere and whose reading asks for a folder that hangs, so that it takes too long too.
    beside: Mutex<Vec<PathBuf>>,
    /// Who hears that a question hangs.
    bell: Mutex<Option<Bell>>,
}

/// A path as the node keeps it, with the signs of its own system on every machine that runs the test.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_str().expect("a text").replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/")).into()
}

fn folder(path: &str) -> Folder {
    Folder::new(path.to_owned()).expect("a folder")
}

impl Node {
    fn writes(&self, path: &str, text: &str) {
        lock(&self.stands).insert(path.into(), Is::File(text.to_owned()));
    }

    fn leads(&self, path: &str, to: &str) {
        let mut stands = lock(&self.stands);
        stands.retain(|at, _| !at.starts_with(path));
        stands.insert(path.into(), Is::Link(to.into()));
    }

    /// Whether a folder stands at `path`, and each link on the way there reads.
    fn is_reached(&self, path: &Folder) -> bool {
        let mut path = PathBuf::from(path.as_str());
        for _ in 0..40 {
            match self.standing(&path) {
                Ok(Standing::Link(to)) => path = path.parent().expect("a folder").join(to),
                stands => return matches!(stands, Ok(Standing::Folder)),
            }
        }
        false
    }

    /// Takes away all that stands at `path` and below it.
    fn removes(&self, path: &str) -> BTreeMap<PathBuf, Is> {
        let mut stands = lock(&self.stands);
        let (gone, left) = std::mem::take(&mut *stands)
            .into_iter()
            .partition(|(at, _)| at.starts_with(path));
        *stands = left;
        gone
    }

    fn turns(&self, turn: Option<Turn>) {
        *lock(&self.turn) = turn;
        self.turned.notify_all();
    }

    /// Declares a project in the checkout `checkout`, which lists `workspaces`.
    fn declares(&self, checkout: &str, project: u8, parent: Option<u8>, workspaces: &[&str]) {
        let parent = parent.map_or_else(String::new, |parent| format!("parent = \"p{parent}\"\n"));
        let list = workspaces.iter();
        let list: String = list
            .map(|path| format!("[[workspace]]\npath = '{path}'\n"))
            .collect();
        let text = format!(
            "id = \"{}\"\nname = \"p{project}\"\n{parent}{list}",
            id(project)
        );
        self.writes(&format!("{checkout}/.hive/project.toml"), &text);
    }

    /// Makes `tree` a worktree of `main` as git lays the two out.
    fn worktree(&self, main: &str, tree: &str) {
        let admin = format!("{main}/.git/worktrees/{}", tree.replace('/', "-"));
        self.writes(&format!("{admin}/commondir"), "../..\n");
        self.writes(&format!("{admin}/gitdir"), &format!("{tree}/.git\n"));
        self.writes(&format!("{main}/.git/HEAD"), "ref: refs/heads/main\n");
        self.writes(&format!("{tree}/.git"), &format!("gitdir: {admin}\n"));
    }

    /// The error of a question about the real path `path`, once it ends.
    fn answers(&self, path: &Path) -> io::Result<()> {
        lock(&self.asked).push(path.to_owned());
        let mut turn = lock(&self.turn);
        let does = turn.as_mut().and_then(|turn| {
            turn.is_of(path).then_some(())?;
            if turn.after > 0 {
                turn.after -= 1;
                return None;
            }
            if let Some(most) = &mut turn.most {
                *most = most.checked_sub(1)?;
            }
            Some(turn.does)
        });
        match does {
            None => Ok(()),
            Some(Does::Fails(kind)) => Err(kind.into()),
            // An error of the device, or on Windows a file that the system cannot open.
            Some(Does::Errs) => Err(io::Error::from_raw_os_error(if cfg!(windows) {
                1920
            } else {
                5
            })),
            Some(Does::Hangs) => {
                if let (Some(rings), Some(turn)) = (&*lock(&self.bell), &*turn) {
                    // A place hangs by its own name, or by where a link leads that stands there.
                    let lies =
                        |folder: &Path| self.real(folder, true).is_ok_and(|at| turn.is_of(&at));
                    let asks = |folder: &Path| lock(&self.beside).iter().any(|one| one == folder);
                    rings(&|folder| turn.is_of(folder) || lies(folder) || asks(folder));
                }
                let is_held = |turn: &mut Option<Turn>| turn.is_some();
                drop(self.turned.wait_while(turn, is_held));
                Ok(())
            }
        }
    }

    fn at(&self, path: &Path) -> Option<Is> {
        lock(&self.stands).get(path).cloned()
    }

    fn is_folder(&self, path: &Path) -> bool {
        let stands = lock(&self.stands);
        let below = stands.keys();
        !stands.contains_key(path) && below.into_iter().any(|one| one.starts_with(path))
    }

    /// The place of `path` with each link on the way followed, and the last one where it `follows`.
    fn real(&self, path: &Path, follows: bool) -> io::Result<PathBuf> {
        let mut path = plain(path);
        for _ in 0..40 {
            let mut above: Vec<PathBuf> = path.ancestors().map(Path::to_owned).collect();
            above.reverse();
            let link = above.iter().find_map(|one| match self.at(one) {
                Some(Is::Link(to)) if follows || *one != path => Some((one.clone(), to)),
                _ => None,
            });
            let Some((link, to)) = link else {
                return Ok(path);
            };
            let below = path.strip_prefix(&link).expect("below the link").to_owned();
            let to = link.parent().expect("a folder").join(to);
            path = plain(&to.join(below));
        }
        Err(io::Error::other("too many links"))
    }

    fn stamp_of(text: &str) -> Stamp {
        Stamp {
            len: text.len() as u64,
            modified: Some(std::time::SystemTime::UNIX_EPOCH),
            identity: None,
        }
    }

    fn items_of(&self, folder: &Path, links: bool) -> io::Result<Vec<Item>> {
        let folder = self.real(folder, true)?;
        self.answers(&folder)?;
        let names: BTreeSet<String> = lock(&self.stands)
            .keys()
            .filter_map(|one| {
                let name = one.strip_prefix(&folder).ok()?.components().next()?;
                Some(name.as_os_str().to_str()?.to_owned())
            })
            .collect();
        let item = |name: String| {
            let path = folder.join(&name);
            let is_link = matches!(self.at(&path), Some(Is::Link(_)));
            let place = if links {
                Ok(path)
            } else {
                self.real(&path, true)
            };
            let (is_folder, stamp) = match place {
                Ok(place) => match self.at(&place) {
                    Some(Is::File(text)) => (false, Some(Self::stamp_of(&text))),
                    _ => (self.is_folder(&place), None),
                },
                Err(_) => (false, None),
            };
            Item {
                name,
                lossy: false,
                link: links && is_link,
                folder: is_folder,
                stamp,
            }
        };
        Ok(names.into_iter().map(item).collect())
    }

    fn bytes(&self, file: &Path, follows: bool) -> io::Result<Vec<u8>> {
        let place = self.real(file, follows)?;
        self.answers(&place)?;
        match self.at(&place) {
            Some(Is::File(text)) => Ok(text.into_bytes()),
            Some(Is::Link(_)) => Err(io::ErrorKind::InvalidInput.into()),
            None if self.is_folder(&place) => Err(io::ErrorKind::IsADirectory.into()),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

impl Files for Node {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.items_of(folder, false)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.items_of(folder, true)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        let place = self.real(file, true)?;
        self.answers(&place)?;
        Ok(match self.at(&place) {
            Some(Is::File(text)) => Some(Self::stamp_of(&text)),
            _ => None,
        })
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.bytes(file, true)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        let place = self.real(path, true)?;
        self.answers(&place)?;
        if self.at(&place).is_some() || self.is_folder(&place) {
            Ok(place)
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let place = self.real(path, false)?;
        self.answers(&place)?;
        match self.at(&place) {
            Some(Is::File(text)) => Ok(Standing::File(Self::stamp_of(&text))),
            Some(Is::Link(to)) => Ok(Standing::Link(to)),
            None if self.is_folder(&place) => Ok(Standing::Folder),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.bytes(file, false)
    }
}

impl Resolve for Node {
    /// The paths are those of macOS on every system that runs the test.
    fn system(&self) -> System {
        System::MacOs
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let named = |path: &Path| Folder::new(plain(path).to_str()?.replace('\\', "/")).ok();
        let Ok(there) = self.canonical(Path::new(folder.as_str())) else {
            return Resolution::default();
        };
        let mut above = there.ancestors().filter(|above| above.parent().is_some());
        let checkout = above.find(|above| Files::standing(self, &above.join(".git")).is_ok());
        let repository = checkout.and_then(|checkout| {
            let git = checkout.join(".git");
            // As the disk: where it gives no answer to one of these, nothing is said of the checkout.
            match Files::standing(self, &git).ok()? {
                Standing::File(_) => {}
                _ => return self.canonical(&git).ok(),
            }
            let text = String::from_utf8(self.read_here(&git).ok()?).ok()?;
            let admin = checkout.join(text.trim_end().strip_prefix("gitdir: ")?);
            let common = self.read_here(&admin.join("commondir")).ok()?;
            let common = String::from_utf8(common).ok()?;
            self.canonical(&admin.join(common.trim_end())).ok()
        });
        Resolution {
            resolved: named(&there),
            checkout: checkout.filter(|_| repository.is_some()).and_then(named),
            repository: repository.as_deref().and_then(named),
            source: None,
        }
    }

    fn stands(&self, path: &str) -> Stands {
        match Files::standing(self, Path::new(path)) {
            Ok(Standing::Folder) => Stands::Folder,
            Ok(Standing::File(_)) => Stands::File,
            Ok(Standing::Link(to)) => Stands::Link(to.display().to_string()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Stands::Nothing,
            Err(_) => Stands::Other,
        }
    }
}

const HIVE: &str = "/home/dev/.hive";

/// Two daemons over one node: one asks the disk as whoever files a session did before there was a picture, and the other goes
/// by the picture.
struct Case {
    node: Arc<Node>,
    clock: SimulatedClock,
    picture: Picture,
    scans: [Watching; 2],
    by_disk: Arc<dyn Checkouts>,
    by_picture: Arc<dyn Checkouts>,
}

impl Drop for Case {
    /// Lets the readers end.
    fn drop(&mut self) {
        self.node.turns(None);
    }
}

impl Case {
    fn new(node: Node) -> Self {
        Self::of(node, ids())
    }

    /// The same, where the ids of the two daemons are `own`.
    fn of(node: Node, own: Ids) -> Self {
        node.writes(&format!("{HIVE}/rules.toml"), "");
        let (node, clock) = (Arc::new(node), SimulatedClock::new(at(0)));
        let person = Some(PathBuf::from("/home/dev"));
        let watching = || {
            Watching::load(
                Path::new(HIVE),
                own,
                Arc::new(clock.clone()),
                Arc::clone(&node) as _,
                Arc::clone(&node) as _,
                person.clone(),
            )
        };
        let mut scans = [watching(), watching()];
        for scan in &mut scans {
            scan.scan();
        }
        let whose = scans[1].whose();
        let picture = over(
            (Arc::clone(&node) as _, Arc::clone(&node) as _),
            Person {
                homes: vec![HIVE.into()],
                whose,
            },
            &clock,
        );
        *lock(&node.bell) = Some(bell(&picture));
        Self {
            by_disk: scans[0].checkouts(person.clone()),
            by_picture: scans[1].checkouts_by(person, &picture),
            node,
            clock,
            picture,
            scans,
        }
    }

    fn passes_by(&self, by: Duration) {
        let millis = u64::try_from(by.as_millis()).expect("a time");
        let by = hive_core::time::Duration::from_millis(millis).expect("a time");
        self.clock.advance(by);
    }

    /// The time of now, some time after all that was asked before.
    fn later(&self) -> Timestamp {
        self.passes_by(Duration::from_millis(5));
        self.clock.now()
    }

    /// Both daemons scan their files.
    fn scan(&mut self) {
        self.passes_by(Duration::from_millis(SCAN_EVERY_MS));
        for scan in &mut self.scans {
            scan.scan();
        }
    }

    /// What the daemon says that goes by the picture, once its first look at `of` is over.
    fn looked(
        &self,
        of: &Reported,
        since: Timestamp,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        self.picture.look_all_over(of, picture_waits());
        let known = || self.by_picture.is_known(of, Some(since));
        self.picture
            .until((self.picture.now(), picture_waits()), known);
        self.by_picture.known_below(of, Some(since))
    }

    /// The roots of the two registries.
    fn roots(&self) -> [BTreeSet<Root>; 2] {
        self.scans
            .each_ref()
            .map(|scan| scan.current().roots().iter().cloned().collect())
    }

    /// The checkouts that each daemon noted, with their times.
    fn noted(&self) -> [String; 2] {
        self.scans
            .each_ref()
            .map(|scan| format!("{:?}", scan.holds().since))
    }

    /// What the files of each registry are, with all that they say.
    fn files(&self) -> [String; 2] {
        self.scans.each_ref().map(|scan| said_by(&scan.current()))
    }
}

/// The project files of `snapshot`, with all that they say.
fn said_by(snapshot: &Snapshot) -> String {
    let files = snapshot.all::<project::ProjectKind>().into_iter();
    files
        .map(|file| format!("{:?} {:?}\n", file.origin, file.definition))
        .collect()
}

/// How long the picture of a test waits for an answer: as long as that takes.
fn picture_waits() -> Duration {
    Duration::from_mins(1)
}

/// The projects that `below` declares in each of `spots` and above them.
fn filed(below: Option<&Arc<dyn Declarations>>, spots: &[&str]) -> Vec<Option<ProjectId>> {
    let of = |spot: &&str| {
        let spelling = Spelling::of(System::MacOs, &folder(spot));
        let above = spelling.ancestors();
        above
            .iter()
            .find_map(|above| below?.declared(ids().node, above))
    };
    spots.iter().map(of).collect()
}

/// Dice that fall the same for one number.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let most = most as u64;
        usize::try_from((mixed ^ (mixed >> 31)) % most).expect("a small number")
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    fn some<T: Copy>(&mut self, of: &[T], most: usize) -> Vec<T> {
        (0..self.below(most + 1)).map(|_| self.one(of)).collect()
    }
}

/// The folders of a node of dice.
const SPOTS: &[&str] = &[
    "/w/shop",
    "/w/shop/api",
    "/w/shop/api/part",
    "/w/tree",
    "/w/tree/api",
    "/w/lab",
    "/w/lab/web",
    "/w",
    "/v/kept",
    "/v/kept/one",
    "/home/dev",
    "/home/dev/notes",
];

/// Where a link of such a node leads.
const LINKS: &[(&str, &str)] = &[
    ("/w/link", "/w/shop/api"),
    ("/w/lab", "/v/kept"),
    ("/w/shop/api", "../tree/api"),
    ("/w/round", "/w/round"),
    ("/w/shop/.hive", "/w/lab/.hive"),
    ("/w/lost", "/x/nowhere"),
    ("/v/kept/one", "/w/tree"),
    ("/w/tree/.hive/project.toml", "/w/shop/.hive/project.toml"),
];

/// Changes one thing on a node.
fn changes(node: &Node, dice: &mut Dice) {
    match dice.below(12) {
        0..=5 => {
            let mut more: Vec<&str> = dice.some(SPOTS, 2);
            more.extend(dice.some(&["/w/link", "/w/lost/deep", "/x/gone"], 1));
            let parent = [None, Some(1), Some(2), Some(3)];
            let project = [1, 2, 3, 4];
            node.declares(
                dice.one(SPOTS),
                dice.one(&project),
                dice.one(&parent),
                &more,
            );
        }
        6 | 7 => node.worktree(
            dice.one(&["/w/shop", "/w/lab"]),
            dice.one(&["/w/tree", "/v/kept"]),
        ),
        8 | 9 => {
            let (link, to) = dice.one(LINKS);
            node.leads(link, to);
        }
        10 => drop(node.removes(&format!("{}/.hive", dice.one(SPOTS)))),
        _ => drop(node.removes(dice.one(&["/w/tree", "/w/lab", "/v/kept", "/w/shop/api"]))),
    }
    for spot in [
        "/w/shop/api/part/a",
        "/w/lab/web/a",
        "/home/dev/notes/a",
        "/v/kept/one/a",
        "/w/tree/api/a",
    ] {
        let is_free = |above: &Path| !matches!(node.at(above), Some(Is::Link(_)));
        if dice.below(3) > 0 && Path::new(spot).ancestors().all(is_free) {
            node.writes(spot, "a");
        }
    }
}

/// The folder of a session, by its own word or by that of a transcript.
fn session(dice: &mut Dice) -> Reported {
    let named = dice.one(&[
        SPOTS,
        SPOTS,
        &["/w/link", "/w/lost", "/w/round", "/x/gone"][..],
    ]);
    let named = folder(dice.one(named));
    if dice.below(3) == 0 {
        Reported::in_a_transcript(named, folder("/home/dev/.claude/projects/a"))
    } else {
        Reported::by_a_hook(named)
    }
}

/// Holds that a rule which answers in `folder` finds there what it finds on the disk, and says whether that is known.
fn finds_the_same(case: &Case, folder: &Folder, told: &str) -> bool {
    let (of, path) = (
        Search::of_a_place(folder.clone()),
        Path::new(folder.as_str()),
    );
    let looks = |files: &dyn Files, places: &dyn Resolve| {
        let by = (files, places);
        (
            place::found(by, path),
            place::Folders::default().place(by, path),
        )
    };
    case.picture
        .brings(std::slice::from_ref(&of), picture_waits());
    // What is known of a folder that gives no answer now is of before, and no rule goes by it.
    let known = case.picture.searched(&of, None);
    let Some(known) = known.ok().filter(|known| !known.is_silent) else {
        return false;
    };
    let given = known.given.made(looks);
    let given = given.unwrap_or_else(|not| panic!("{told}: it did not ask for {:?}", not.met));
    assert_eq!(given, looks(&*case.node, &*case.node), "{told}");
    true
}

/// How many sessions of nodes of dice were filed, and how many wait, and of how many folders everything is known.
#[derive(Default, Debug)]
struct Count {
    places: usize,
    filed: usize,
    in_a_checkout: usize,
    waits: usize,
}

/// Holds one node of dice.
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
            // A checkout that is back is read by the scan, by the picture as by the disk.
            case.scan();
            case.scan();
        }
        if fails {
            // An error that says something, or of which no rule knows.
            let errors = [Does::Errs, Does::Fails(io::ErrorKind::PermissionDenied)];
            case.node.turns(Some(Turn {
                after: 0,
                most: None,
                folders: vec![dice.one(SPOTS).into()],
                does: dice.one(&errors),
            }));
        }
        // What a step before asked is too old, as each asks the disk of its own step. What is read still would be late.
        is_at_rest(&case.picture);
        case.passes_by(LATELY + Duration::from_secs(1));
        for scan in &case.scans {
            scan.once.again(|_| ());
        }
        let of = session(&mut dice);
        count.places += usize::from(finds_the_same(
            &case,
            of.folder(),
            &told("what a rule finds"),
        ));
        let before = state(&case);
        let since = case.later();
        let given = case.looked(&of, since);
        let not = given.as_ref().err().cloned();
        let Ok(given) = given else {
            assert_eq!(
                state(&case),
                before,
                "{}",
                told("nothing of it is in the registry")
            );
            count.waits += 1;
            assert!(
                !case.node.is_reached(of.folder()),
                "{} {of:?}: {not:?}",
                told("its own folder answers, and it waits")
            );
            continue;
        };
        let by_disk = match of.file() {
            Some(file) => (case.node.resolve_named(of.folder(), file).resolved)
                .and_then(|folder| case.by_disk.below(&folder)),
            None => case.by_disk.below(of.folder()),
        };
        count.filed += 1;
        count.in_a_checkout += usize::from(given.is_some());
        assert_eq!(
            given.is_some(),
            by_disk.is_some(),
            "{} {of:?}",
            told("a checkout holds it")
        );
        let [own, known] = [&given, &by_disk].map(|below| filed(below.as_ref(), SPOTS));
        assert_eq!(own, known, "{} {of:?}", told("its project"));
        let [disk, picture] = case.roots();
        assert_eq!(picture, disk, "{} {of:?}", told("the roots"));
        let [disk, picture] = case.files();
        assert_eq!(picture, disk, "{} {of:?}", told("the files"));
        let [disk, picture] = case.noted();
        assert_eq!(picture, disk, "{} {of:?}", told("since when each is one"));
    }
}

/// A session is filed by the same checkouts, files and folders as by the disk, wherever dice put them, with links, worktrees
/// and errors, by the word of a hook and by that of a transcript. Where the picture says that nobody knows, the registry is
/// as it was.
///
/// They are 200 nodes, or as many as `HIVE_DICE_NODES` says, for a run by hand after a change to the search. 2,000 of them take more
/// than a minute.
#[test]
fn a_session_is_filed_as_by_the_disk() {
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
        count.in_a_checkout > least(10) && count.waits > least(1),
        "{count:?}: {RULES}"
    );
    assert!(
        count.filed > 3 * count.waits && count.places > least(25),
        "{count:?}: {RULES}"
    );
}

/// A worktree beside its main checkout, whose files name a folder on another drive, and a checkout that has nothing to do with
/// them.
fn shop() -> Node {
    let node = Node::default();
    node.declares("/w/shop", 1, None, &["/v/kept", "/w/shop/api"]);
    node.declares("/w/shop/api", 2, Some(1), &[]);
    node.worktree("/w/shop", "/w/tree");
    node.declares("/w/tree", 1, None, &["/w/link"]);
    node.declares("/w/tree/api", 2, Some(1), &[]);
    node.leads("/w/link", "/v/kept");
    node.writes("/v/kept/a", "a");
    node.writes("/w/tree/api/a", "a");
    node.declares("/o/lab", 3, None, &[]);
    node
}

fn hook(path: &str) -> Reported {
    Reported::by_a_hook(folder(path))
}

/// The folder of a session in that worktree, below another project of it.
const TREE: &str = "/w/tree/api";

/// The checkout that has nothing to do with the others.
const LAB: &str = "/o/lab";

/// All that a case holds of the two registries.
fn state(case: &Case) -> impl PartialEq + std::fmt::Debug + use<> {
    (case.roots(), case.files(), case.noted())
}

/// The same once the disk answers again. What came too late the last time is waited for by nobody, so it takes a pass more.
fn is_filed_in_the_end(case: &Case, told: &str) {
    case.node.turns(None);
    is_at_rest(&case.picture);
    case.passes_by(AGAIN + Duration::from_secs(1));
    for _ in 0..3 {
        case.picture.asks_again();
        is_at_rest(&case.picture);
        if case.looked(&hook(TREE), case.later()).is_ok() {
            break;
        }
        is_at_rest(&case.picture);
    }
    is_filed(case, TREE, told);
}

/// Holds that the two daemons file a session in `path` alike, and by a checkout.
fn is_filed(case: &Case, path: &str, told: &str) {
    let of = hook(path);
    let given = case.looked(&of, case.later());
    let given = given.unwrap_or_else(|not| panic!("{told}: {path} waits for {not:?}: {RULES}"));
    let by_disk = case.by_disk.below(of.folder());
    assert!(given.is_some(), "{told}: {path} is in a checkout: {RULES}");
    let [own, known] = [&given, &by_disk].map(|below| filed(below.as_ref(), &[path, "/v/kept"]));
    assert_eq!(own, known, "{told}: {path}: {RULES}");
}

/// The disk hangs from each question on that the search for a session asks, or gives up. Nothing of that session is in the
/// registry then, and another one goes on meanwhile. Once the disk answers, the first is filed as by the disk.
#[test]
fn a_disk_that_hangs_at_any_question_holds_up_one_session_and_changes_nothing() {
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let (mut after, mut waits) = (0, 0);
        loop {
            let told = format!("{does:?} after {after} questions");
            let case = Case::new(shop());
            let before = state(&case);
            case.node.turns(Some(Turn {
                after,
                most: None,
                folders: vec!["/w".into()],
                does,
            }));
            let given = case.looked(&hook(TREE), case.later());
            if given.is_ok() {
                // The last questions are those for the folders that the files name, which hold up no session.
                let turn = lock(&case.node.turn);
                if turn.as_ref().is_some_and(|turn| turn.after > 0) {
                    break;
                }
            } else {
                waits += 1;
                assert_eq!(state(&case), before, "{told}: {RULES}");
            }
            let other = case.looked(&hook("/o/lab"), case.later());
            let other =
                other.unwrap_or_else(|not| panic!("{told}: another waits for {not:?}: {RULES}"));
            assert_eq!(
                filed(other.as_ref(), &["/o/lab"]),
                [Some(id(3))],
                "{told}: {RULES}"
            );
            is_filed_in_the_end(&case, &told);
            after += 1;
        }
        assert!(
            waits > 30 && after > waits,
            "{waits} of {after} questions: {RULES}"
        );
    }
}

/// The folder of a session that nobody waits for: one that another file names. Where its drive is away, the session in the
/// checkout of that file is filed at once, and that folder counts by its spelling, as one that is gone. It counts by where it
/// lies once the drive is there.
#[test]
fn a_folder_that_another_file_names_holds_up_no_session_but_its_own() {
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let case = Case::new(shop());
        case.node.turns(Some(Turn {
            after: 0,
            most: None,
            folders: vec!["/v".into()],
            does,
        }));
        let given = case.looked(&hook(TREE), case.later());
        let given = given.unwrap_or_else(|not| panic!("{does:?}: it waits for {not:?}: {RULES}"));
        assert_eq!(
            filed(given.as_ref(), &[TREE]),
            [Some(id(2))],
            "{does:?}: {RULES}"
        );
        let is_there = |given: &Option<Arc<dyn Declarations>>, path: &str| {
            let spelling = Spelling::of(System::MacOs, &folder(path));
            given
                .as_ref()
                .and_then(|given| given.declared(ids().node, &spelling))
        };
        assert_eq!(
            is_there(&given, "/w/link"),
            Some(id(1)),
            "by its spelling: {RULES}"
        );

        // A session whose own folder lies there waits, by the link as by its place, and is not filed by the spelling.
        let before = state(&case);
        for own in ["/w/link", "/v/kept"] {
            let waits = case.looked(&hook(own), case.later());
            assert!(waits.is_err(), "{does:?}: {own}: {RULES}");
        }
        assert_eq!(state(&case), before, "{does:?}: {RULES}");

        is_filed_in_the_end(&case, "the drive is back");
        let given = case.looked(&hook(TREE), case.later()).expect("it is known");
        assert_eq!(
            is_there(&given, "/w/link"),
            None,
            "{does:?}: by its place: {RULES}"
        );
        assert_eq!(
            is_there(&given, "/v/kept"),
            Some(id(1)),
            "{does:?}: {RULES}"
        );
    }
}

/// The drive goes in the middle of the search, and from then on the system says that nothing is there. What was met before and
/// what was missed then are of two moments, so the session is not filed by half of its files: it is filed by all of them, or
/// nothing of it is done.
#[test]
fn a_drive_that_goes_in_the_middle_of_a_search_files_nothing_by_half() {
    let roots = {
        let case = Case::new(shop());
        is_filed(&case, TREE, "while the drive is there");
        case.roots()
    };
    let mut missed = 0;
    for after in 0.. {
        let told = format!("after {after} questions");
        let case = Case::new(shop());
        let before = state(&case);
        case.node.turns(Some(Turn {
            after,
            most: None,
            folders: vec!["/w".into()],
            does: Does::Fails(io::ErrorKind::NotFound),
        }));
        let given = case.looked(&hook(TREE), case.later()).ok().flatten();
        if given.is_some() {
            assert_eq!(
                filed(given.as_ref(), &[TREE]),
                [Some(id(2))],
                "{told}: {RULES}"
            );
            assert_eq!(case.roots()[1], roots[1], "{told}: {RULES}");
        } else {
            missed += 1;
            assert_eq!(state(&case), before, "{told}: {RULES}");
        }
        let turn = lock(&case.node.turn);
        if turn.as_ref().is_some_and(|turn| turn.after > 0) {
            break;
        }
    }
    assert!(missed > 30, "{missed}: {RULES}");
}

/// The main checkout of a worktree lies on a drive that is away. Its files count for the worktree, so the session waits and is
/// not filed without them.
#[test]
fn a_session_in_a_worktree_waits_for_its_main_checkout() {
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let node = Node::default();
        node.declares("/v/main", 1, None, &[]);
        node.worktree("/v/main", "/w/tree");
        node.declares(TREE, 2, Some(1), &[]);
        *lock(&node.beside) = vec![TREE.into()];
        let case = Case::new(node);
        let before = state(&case);
        case.node.turns(Some(Turn {
            after: 0,
            most: None,
            folders: vec!["/v".into()],
            does,
        }));
        assert!(
            case.looked(&hook(TREE), case.later()).is_err(),
            "{does:?}: {RULES}"
        );
        assert_eq!(state(&case), before, "{does:?}: {RULES}");
        is_filed_in_the_end(&case, "the drive is back");
        let [disk, picture] = case.roots();
        assert_eq!(picture, disk, "{does:?}: {RULES}");
        assert!(
            picture.contains(&Root::Repository("/v/main".into())),
            "{does:?}: {RULES}"
        );
    }
}

/// An error of which no rule knows, and each other one that says something, is taken as the disk's own search takes it,
/// wherever it comes: at each path that the search asks for.
#[test]
fn an_error_is_taken_as_by_the_disk() {
    let paths = {
        let case = Case::new(shop());
        lock(&case.node.asked).clear();
        case.by_disk.below(&folder(TREE));
        let asked: BTreeSet<PathBuf> = lock(&case.node.asked).iter().cloned().collect();
        asked
    };
    assert!(paths.len() > 20, "{paths:?}");
    let errors = [
        Does::Errs,
        Does::Fails(io::ErrorKind::PermissionDenied),
        Does::Fails(io::ErrorKind::NotFound),
    ];
    let mut waits = 0;
    for path in &paths {
        for does in errors {
            let case = Case::new(shop());
            case.node.turns(Some(Turn {
                after: 0,
                most: None,
                folders: vec![path.clone()],
                does,
            }));
            let told = format!("{} {does:?}", path.display());
            let before = state(&case);
            let given = match case.looked(&hook(TREE), case.later()) {
                Ok(given) => given,
                Err(not) => {
                    assert_eq!(state(&case), before, "{told}: {RULES}");
                    // Where nothing at all is known of the folder itself, its session waits.
                    let is_its_own = does == Does::Errs && Path::new(TREE).starts_with(path);
                    assert!(is_its_own, "{told}: it waits for {not:?}: {RULES}");
                    waits += 1;
                    continue;
                }
            };
            let by_disk = case.by_disk.below(&folder(TREE));
            let [own, disk] = [&given, &by_disk].map(|below| filed(below.as_ref(), SPOTS));
            assert_eq!(own, disk, "{told}: {RULES}");
            let [disk, picture] = case.roots();
            assert_eq!(picture, disk, "{told}: {RULES}");
            let [disk, picture] = case.files();
            assert_eq!(picture, disk, "{told}: {RULES}");
        }
    }
    let own = paths
        .iter()
        .filter(|path| Path::new(TREE).starts_with(path));
    let own = own.count();
    assert!(own >= 3, "{paths:?}");
    assert_eq!(waits, own, "{RULES}");
}

/// A folder is made a checkout, and a session begins in it at once. What was read a moment before says that nothing is there,
/// and says nothing of that session: it is filed by its project.
#[test]
fn a_session_that_begins_right_after_its_checkout_was_made_is_filed_by_it() {
    for is_worktree in [false, true] {
        let node = shop();
        node.writes("/w/new/a", "a");
        let case = Case::new(node);
        let of = hook("/w/new");
        let none = case.looked(&of, case.later());
        assert!(
            none.is_ok_and(|given| given.is_none()),
            "no checkout yet: {RULES}"
        );
        // A moment later, by the same clock, somebody clones, or adds a worktree.
        if is_worktree {
            case.node.worktree("/w/shop", "/w/new");
        }
        case.node.declares("/w/new", 1, None, &[]);
        let since = case.later();
        let memory = case.by_picture.known_below(&of, None);
        assert!(
            memory.is_ok_and(|given| given.is_none()),
            "the memory says so still: {RULES}"
        );
        let known = case.by_picture.known_below(&of, Some(since));
        assert!(known.is_err(), "and nothing of this session: {RULES}");
        let given = case.looked(&of, since).expect("the disk answers");
        assert_eq!(filed(given.as_ref(), &["/w/new"]), [Some(id(1))], "{RULES}");
    }
}

/// The drive of a folder went since it was read. What was known then says nothing of a session that begins now, since its
/// checkout may have been made in between. It waits, and one that asks for no such time goes by what was known.
#[test]
fn a_session_on_a_drive_that_went_is_not_filed_by_what_was_known_before() {
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let case = Case::new(shop());
        let of = hook(TREE);
        is_filed(&case, TREE, "while the drive is there");
        case.node.turns(Some(Turn {
            after: 0,
            most: None,
            folders: vec!["/w".into()],
            does,
        }));
        let given = case.looked(&of, case.later());
        assert!(given.is_err(), "{does:?}: {RULES}");
        assert!(
            case.by_picture.known_below(&of, None).is_ok(),
            "{does:?}: {RULES}"
        );
        is_filed_in_the_end(&case, "the drive is back");
    }
}

/// While nobody read a folder yet that a new file names, nothing was done of what the first phase found. The folder is one of
/// this node, and its answer is on the way.
#[test]
fn nothing_is_done_before_the_folders_of_the_new_files_are_known() {
    let case = Case::new(shop());
    let since = case.later();
    let of = hook(TREE);
    // The search is made, and nobody asked for the folders that its files name.
    case.picture.look_all_over(&of, picture_waits());
    let before = state(&case);
    let missed = case.by_picture.known_below(&of, Some(since)).err();
    let missed = missed.expect("nobody asked for the folders of the files");
    let named = ["/w", "/v/kept", HIVE].map(Path::new);
    assert!(
        named.iter().any(|one| missed.at.starts_with(one)),
        "{missed:?}: {RULES}"
    );
    assert_eq!(state(&case), before, "{RULES}");
    is_filed(&case, TREE, "once they are known");
}

/// Another thread gives the registry a checkout between the two phases, as one that places a worker does. The second phase does
/// nothing then, since nobody asked for the folders of what stands there now.
#[test]
fn nothing_is_added_to_a_registry_that_took_something_meanwhile() {
    let case = Case::new(shop());
    let adds = case.scans[1].adds(None);
    let of = Search::of_a_session(&hook(TREE));
    let node = case.node.as_ref();
    let first = adds
        .looks
        .first(&of, node, node)
        .expect("the folder is there");
    lock(&adds.looks.registry).add_repository(Path::new("/o/lab"), node);
    let before = state(&case);
    assert!(adds.adds(&first, node).is_none(), "{RULES}");
    assert_eq!(state(&case), before, "{RULES}");
    let first = adds
        .looks
        .first(&of, node, node)
        .expect("the folder is there");
    assert!(
        adds.adds(&first, node)
            .is_some_and(|stands| stands.is_some()),
        "{RULES}"
    );
    assert_ne!(state(&case), before, "{RULES}");
}

/// A checkout was gone with its folder and is made anew, as a worktree of the same name. Its session waits for the next scan,
/// which is asked for at once, and is filed by the files that stand there now, as by the disk.
#[test]
fn a_session_in_a_checkout_that_is_back_waits_for_one_scan() {
    let mut case = Case::new(shop());
    is_filed(&case, "/w/tree", "before");
    case.node.removes("/w/tree");
    case.scan();
    case.node.worktree("/w/shop", "/w/tree");
    case.node.declares("/w/tree", 4, None, &[]);
    is_at_rest(&case.picture);
    let rounds = case.scans[1].rounds();
    let is_wanted = || {
        let wanted = std::pin::pin!(rounds.wanted());
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        wanted.poll(&mut cx).is_ready()
    };
    assert!(!is_wanted(), "nobody waits yet: {RULES}");
    let (of, since) = (hook("/w/tree"), case.later());
    let before = state(&case);
    assert!(
        case.looked(&of, since).is_err(),
        "nobody read its files: {RULES}"
    );
    assert_eq!(state(&case), before, "{RULES}");
    assert!(is_wanted(), "the scan is asked for: {RULES}");
    assert!(
        case.by_picture.known_below(&of, Some(since)).is_err(),
        "it waits on: {RULES}"
    );
    assert!(!is_wanted(), "and asks once: {RULES}");
    case.scan();
    let given = case
        .by_picture
        .known_below(&of, Some(since))
        .expect("the scan read it");
    let by_disk = case.by_disk.below(of.folder());
    let [own, disk] = [&given, &by_disk].map(|below| filed(below.as_ref(), &["/w/tree"]));
    assert_eq!((&own, &own), (&disk, &vec![Some(id(4))]), "{RULES}");
}
