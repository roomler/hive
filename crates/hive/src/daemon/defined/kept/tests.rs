use std::sync::mpsc::{Receiver, Sender, channel};

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::id::{AgentId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId};
use hive_core::place::System;
use hive_core::placement::{Placement, PlacementFields, Tier};
use hive_core::time::Duration as Span;
use hive_registry::file::{Disk as FilesOnDisk, Item, Stamp};
use hive_registry::version::SCAN_EVERY_MS;
use hive_router::rules::stood::Now;
use hive_router::rules::ways::Why;
use hive_router::shadow::decide::Facts;
use hive_router::shadow::writer::OfRoutes;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::ingest::Home;
use hive_store::ingest::places::{Disk, Resolution};
use hive_testkit::runner::home::Home as TestHome;
use serde_json::json;

use super::*;
use crate::daemon::diagnostics::Queue;

/// Where the rule is stated.
const RULE: &str = "the module doc of crates/hive/src/daemon/defined/kept.rs";

pub(in crate::daemon::defined) fn at(minute: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000 + minute * 60_000).expect("a time")
}

pub(in crate::daemon::defined) fn ids() -> Home {
    Home {
        node: NodeId::new(at(0), [0x11; RANDOM_BYTES]),
        person: PersonId::new(at(0), [0x12; RANDOM_BYTES]),
        unfiled: ProjectId::new(at(0), [0x13; RANDOM_BYTES]),
    }
}

pub(in crate::daemon::defined) fn id(number: u8) -> ProjectId {
    let text = format!("019af463-8f9b-700{number}-8203-040506070809");
    text.parse().expect("an id")
}

pub(in crate::daemon::defined) const CLIENTS: u8 = 1;
pub(in crate::daemon::defined) const SHOP: u8 = 2;

/// The folders of a test: the home of the daemon, and beside it the checkouts, by their canonical paths.
pub(in crate::daemon::defined) struct World {
    pub(in crate::daemon::defined) home: TestHome,
    pub(in crate::daemon::defined) clock: Arc<SimulatedClock>,
    store: MemoryStore,
}

impl World {
    pub(in crate::daemon::defined) fn new(name: &str) -> Self {
        Self {
            home: TestHome::new(name).expect("a home of the test"),
            clock: Arc::new(SimulatedClock::new(at(0))),
            store: MemoryStore::new(StoreId::from_uuid(uuid::Uuid::nil())),
        }
    }

    pub(in crate::daemon::defined) fn hive(&self) -> PathBuf {
        self.home.folder().join("hive-home")
    }

    pub(in crate::daemon::defined) fn file(&self) -> PathBuf {
        self.hive().join(CHECKOUTS_FILE)
    }

    pub(in crate::daemon::defined) fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = path
            .split('/')
            .fold(self.home.folder().to_owned(), |file, name| file.join(name));
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folders");
        std::fs::write(&file, text).expect("a file of a test");
        file
    }

    /// Declares a project in the checkout `checkout`, and gives the canonical folder of the checkout.
    pub(in crate::daemon::defined) fn declare(
        &self,
        checkout: &str,
        (number, name): (u8, &str),
        parent: Option<&str>,
    ) -> PathBuf {
        let parent = parent.map_or_else(String::new, |parent| format!("parent = \"{parent}\"\n"));
        let text = format!("id = \"{}\"\nname = \"{name}\"\n{parent}", id(number));
        self.write(&format!("{checkout}/.hive/project.toml"), &text);
        let folder = self.home.folder().join(checkout);
        FilesOnDisk.canonical(&folder).expect("the checkout")
    }

    /// A start of the daemon over the disk, with what it says.
    pub(in crate::daemon::defined) fn start_on_disk(&self) -> (Watching, Queue) {
        self.start_on(Arc::new(FilesOnDisk), Arc::new(Disk))
    }

    /// A start of the daemon over `files` and `places`, with what it says.
    fn start_on(&self, files: Arc<dyn Files>, places: Arc<dyn Resolve>) -> (Watching, Queue) {
        let (said, lines) = Diagnostics::new();
        let clock = Arc::clone(&self.clock) as Arc<dyn Clock>;
        let watching = Watching::load(&self.hive(), ids(), clock, files, places, None);
        let watching = watching.keeping(&said, || Box::new(self.store.reader()), None);
        (watching, lines)
    }

    /// A start that has nothing to say, and its first scan.
    pub(in crate::daemon::defined) fn start(&self) -> Watching {
        let (mut watching, lines) = self.start_on_disk();
        self.scan(&mut watching);
        assert_eq!(lines.taken(), "", "{RULE}");
        watching
    }

    /// The checkouts that the file names.
    pub(in crate::daemon::defined) fn kept(&self) -> Vec<PathBuf> {
        match read(&self.hive()) {
            Found::Kept(kept) => kept.checkouts.into_keys().collect(),
            _ => panic!("the file reads: {RULE}"),
        }
    }

    /// Writes a file that names `checkouts`, each one since the first minute.
    fn keep(&self, checkouts: &[&Path]) {
        let checkouts = checkouts.iter().map(|one| ((*one).to_owned(), at(0)));
        super::write(&self.hive(), &of(checkouts.collect())).expect("the file is written");
    }

    pub(in crate::daemon::defined) fn scan(&self, watching: &mut Watching) -> Option<String> {
        (self.clock).advance(Span::from_millis(SCAN_EVERY_MS).expect("an interval"));
        watching.scan().map(|(_, said)| said)
    }

    /// The log records that a session was in `folder` on this node.
    fn recorded(&mut self, number: u16, folder: &Path) {
        self.recorded_on(ids().node, number, folder);
    }

    fn recorded_on(&mut self, node: NodeId, number: u16, folder: &Path) {
        let folder = folder.to_str().expect("a text");
        let system = serde_json::to_value(Disk.system()).expect("a system");
        let event = json!({
            "id": format!("01b90000-0000-7000-8ffd-{number:012}"),
            "at": at(0), "node": node, "source": "hive",
            "run": null, "agent": null, "session": null, "turn": null, "actor": null,
            "kind": "workspace.recorded", "version": 1,
            "data": {"workspace": Folder::new(folder).expect("a folder").workspace(node),
                "system": system, "folder": folder, "resolved": folder,
                "source": null, "checkout": null, "repository": null},
        });
        self.store
            .append(vec![event.to_string()])
            .expect("the log takes the record");
    }
}

/// Checkouts and nothing else.
fn of(checkouts: BTreeMap<PathBuf, Timestamp>) -> Contents {
    Contents::of(checkouts, Arc::default(), VecDeque::new())
}

/// The project `path` waits, of which no file says anything any more.
pub(in crate::daemon::defined) fn gone(path: &str) -> OfRoutes {
    OfRoutes::Waits(Why::Moved {
        project: ProjectPath::new(path).expect("a path"),
        now: Now::Gone,
    })
}

pub(in crate::daemon::defined) fn text(folder: &Path) -> Folder {
    super::folder(folder).expect("a folder")
}

/// A session of `project` that started at `started`.
pub(in crate::daemon::defined) fn session(project: ProjectId, started: Timestamp) -> Facts {
    Facts {
        session: SessionId::new(started, [0x21; RANDOM_BYTES]),
        agent: AgentId::new(started, [0x22; RANDOM_BYTES]),
        run: RunId::new(started, [0x23; RANDOM_BYTES]),
        project,
        started_at: started,
        role: None,
        found: Placement::new(PlacementFields::Observed {
            harness: "claude-code".parse().expect("a harness"),
            model: None,
            effort: None,
            node: ids().node,
            workspace: text(Path::new("shop")).workspace(ids().node),
            account: None,
        })
        .expect("an observed placement"),
    }
}

/// What the daemon gives a session in `checkout`, as its writer of shadow mode asks it.
pub(in crate::daemon::defined) fn given(
    watching: &Watching,
    facts: &Facts,
    checkout: &Path,
) -> OfRoutes {
    let checkouts = watching.checkouts(None);
    checkouts.below(&text(checkout));
    checkouts.policies().policy(facts, Some(&text(checkout)))
}

pub(in crate::daemon::defined) fn unknown(checkout: &Path) -> OfRoutes {
    let file = checkout.join(".hive").join("project.toml");
    OfRoutes::Waits(Why::Unknown {
        file: file.display().to_string(),
    })
}

pub(in crate::daemon::defined) fn tier(given: OfRoutes) -> Tier {
    match given {
        OfRoutes::By(policy) => policy.default,
        other => panic!("{other:?} and no policy: {RULE}"),
    }
}

/// The only file of a project goes while the daemon runs. The sessions of the project wait, also after a
/// restart, those of a run that starts then too, and until the file is back.
#[test]
fn a_restart_ends_no_wait_for_a_project_file_that_was_lost() {
    let world = World::new("kept-lost");
    let clients = "[default]\ntier = \"fast\"\n";
    world.write("hive-home/projects/clients/router.toml", clients);
    let project = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &project);
    let shop = world.declare("shop", (SHOP, "shop"), Some("clients"));
    let of_shop = session(id(SHOP), at(1));

    let mut watching = world.start();
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
    world.scan(&mut watching);
    std::fs::remove_file(shop.join(".hive").join("project.toml")).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(given(&watching, &of_shop, &shop), gone("clients/shop"));
    drop(watching);

    let watching = world.start();
    assert_eq!(
        given(&watching, &of_shop, &shop),
        gone("clients/shop"),
        "{RULE}"
    );
    let later = session(ids().unfiled, at(9));
    assert_eq!(
        given(&watching, &later, &shop),
        gone("clients/shop"),
        "{RULE}"
    );
    // A project file of the checkout that does not load is named first, before the place that is lost and before
    // its router file, which does not load either.
    world.write("shop/.hive/project.toml", "id = \n");
    world.write("shop/.hive/router.toml", "[[rule]\n");
    let watching = world.start();
    assert_eq!(given(&watching, &of_shop, &shop), unknown(&shop));
    drop(watching);

    std::fs::remove_file(shop.join(".hive").join("router.toml")).expect("the file goes");
    world.declare("shop", (SHOP, "shop"), Some("clients"));
    let watching = world.start();
    assert_eq!(tier(given(&watching, &of_shop, &shop)), Tier::Fast);
}

/// The parent of a project is declared in a checkout of its own. After a restart it is known before a
/// session starts there, so no launch waits for a file that is right.
#[test]
fn a_parent_that_another_checkout_declares_is_known_after_a_restart() {
    let world = World::new("kept-parent");
    let clients = world.declare("clients", (CLIENTS, "clients"), None);
    world.write("clients/.hive/router.toml", "[default]\ntier = \"fast\"\n");
    let shop = world.declare("shop", (SHOP, "shop"), Some("clients"));
    let of_shop = session(id(SHOP), at(1));
    let mut watching = world.start();
    let waits = given(&watching, &of_shop, &shop);
    let undeclared = matches!(waits, OfRoutes::Waits(Why::Undeclared { .. }));
    assert!(undeclared, "no session started in clients: {waits:?}");
    given(&watching, &session(id(CLIENTS), at(1)), &clients);
    let said = world.scan(&mut watching).expect("two checkouts came");
    assert!(said.contains("2 checkouts"), "{said}");
    drop(watching);

    let (mut watching, _) = world.start_on_disk();
    assert_eq!(
        tier(given(&watching, &of_shop, &shop)),
        Tier::Fast,
        "{RULE}"
    );
    assert_eq!(
        world.scan(&mut watching),
        None,
        "a kept checkout is no news"
    );
}

/// A session that started before its folder had a project file is placed once the file comes. One that
/// started in a checkout whose file did not load is filed as unfiled work as well, and waits also when the
/// file loads again.
#[test]
fn a_session_that_started_while_the_file_was_broken_waits_when_it_loads_again() {
    let world = World::new("kept-broken");
    let folder = world.home.folder().join("shop");
    std::fs::create_dir_all(&folder).expect("the folder");
    let shop = FilesOnDisk.canonical(&folder).expect("the folder");
    let early = session(ids().unfiled, world.clock.now());
    let mut watching = world.start();
    world.declare("shop", (SHOP, "shop"), None);
    assert_eq!(tier(given(&watching, &early, &shop)), Tier::Standard);
    world.scan(&mut watching);

    world.write("shop/.hive/project.toml", "id = \n");
    drop(watching);
    let watching = world.start();
    let broken = session(ids().unfiled, world.clock.now());
    assert_eq!(given(&watching, &broken, &shop), unknown(&shop));
    drop(watching);
    world.declare("shop", (SHOP, "shop"), None);
    let mut watching = world.start();
    assert_eq!(given(&watching, &broken, &shop), unknown(&shop), "{RULE}");
    assert_eq!(tier(given(&watching, &early, &shop)), Tier::Standard);

    // The first file of another checkout is broken as the first session comes.
    world.write("other/.hive/project.toml", "id = \n");
    let other = FilesOnDisk
        .canonical(&world.home.folder().join("other"))
        .expect("the checkout");
    let first = session(ids().unfiled, world.clock.now());
    assert_eq!(given(&watching, &first, &other), unknown(&other));
    world.scan(&mut watching);
    world.declare("other", (CLIENTS, "clients"), None);
    drop(watching);
    let watching = world.start();
    assert_eq!(given(&watching, &first, &other), unknown(&other), "{RULE}");
}

/// A checkout leaves the file where its folder is gone and the folder above it is there, and stays where
/// that is gone too, as on a drive that is away.
#[test]
fn a_checkout_is_kept_until_its_folder_is_surely_gone() {
    let world = World::new("kept-gone");
    let near = world.declare("near", (SHOP, "shop"), None);
    let far = world.declare("drive/far", (CLIENTS, "clients"), None);
    let mut watching = world.start();
    for checkout in [&near, &far] {
        watching.checkouts(None).below(&text(checkout));
    }
    world.scan(&mut watching);
    let kept = || world.kept();
    let mut both = vec![far.clone(), near.clone()];
    both.sort();
    assert_eq!(kept(), both);
    let drive = far.parent().expect("the drive").to_owned();
    let away = world.home.folder().join("away");
    std::fs::rename(&drive, &away).expect("the drive goes");
    std::fs::remove_dir_all(&near).expect("the checkout goes");
    world.scan(&mut watching);
    assert_eq!(kept(), std::slice::from_ref(&far), "{RULE}");
    drop(watching);

    // A start without the drive keeps it, and it is a checkout again once it is asked for after the drive came
    // back, or once a session starts there.
    let mut watching = world.start();
    assert_eq!(kept(), std::slice::from_ref(&far), "{RULE}");
    assert_eq!(watching.registry().repositories(), Vec::<PathBuf>::new());
    std::fs::rename(&away, &drive).expect("the drive is back");
    let other = world.start();
    assert_eq!(other.registry().repositories(), std::slice::from_ref(&far));
    looked(&watching);
    assert_eq!(watching.registry().repositories(), Vec::<PathBuf>::new());
    std::fs::remove_file(far.join(".hive").join("project.toml")).expect("the file goes");
    let of_clients = session(id(CLIENTS), at(1));
    assert_eq!(
        given(&watching, &of_clients, &far),
        gone("clients"),
        "{RULE}"
    );
    world.scan(&mut watching);
    assert_eq!(kept(), std::slice::from_ref(&far));
    std::fs::remove_dir_all(&far).expect("the checkout goes");
    world.scan(&mut watching);
    assert_eq!(kept(), Vec::<PathBuf>::new(), "{RULE}");
}

/// Waits for what the remembered checkouts answer that are asked for now.
fn looked(watching: &Watching) {
    let looks = watching.ask_for_the_kept();
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
}

/// A drive that was away at the start is asked for again after a minute, and brings its checkout back with
/// no session there.
#[test]
fn a_drive_that_comes_back_brings_its_checkouts_back() {
    let world = World::new("kept-back");
    let far = world.declare("drive/far", (CLIENTS, "clients"), None);
    world.keep(&[&far]);
    let drive = far.parent().expect("the drive").to_owned();
    let away = world.home.folder().join("away");
    std::fs::rename(&drive, &away).expect("the drive goes");
    let (mut watching, _) = world.start_on_disk();
    std::fs::rename(&away, &drive).expect("the drive is back");
    looked(&watching);
    assert_eq!(watching.registry().repositories(), Vec::<PathBuf>::new());
    (world.clock).advance(Span::from_millis(60_000).expect("a minute"));
    let (first, looks) = watching.scan_and_ask();
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    assert_eq!(
        watching.registry().repositories(),
        std::slice::from_ref(&far),
        "{RULE}"
    );
    // It may have come before that scan ended.
    let said = first.map(|(_, said)| said);
    let said = (said.or_else(|| world.scan(&mut watching))).expect("a checkout came");
    assert!(said.contains("1 checkouts"), "{said}");
}

/// The files of the disk, of which one folder says that nobody may ask for it.
struct Refused(PathBuf);

impl Files for Refused {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        FilesOnDisk.items(folder)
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
        if path == self.0 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        FilesOnDisk.standing(path)
    }
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        FilesOnDisk.read_here(file)
    }
}

/// A folder that nobody may ask for stays a checkout.
#[test]
fn a_folder_that_may_not_be_asked_for_is_not_gone() {
    let world = World::new("kept-refused");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    world.keep(&[&shop]);
    let files = Arc::new(Refused(shop.clone()));
    let (mut watching, _) = world.start_on(files, Arc::new(Disk));
    world.scan(&mut watching);
    assert_eq!(world.kept(), [shop], "{RULE}");
}

/// Without a file that reads the checkouts come from the folders that the log records, and the start says
/// why. A write that fails is said once and tried again.
#[test]
fn a_file_that_does_not_read_is_said_and_filled_from_the_log() {
    let mut world = World::new("kept-filled");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    let below = shop.join("src");
    std::fs::create_dir_all(&below).expect("a folder");
    // The folder of the checkout is on the second page of the log.
    let gone = world.home.folder().join("gone");
    world.recorded(1, &gone);
    let top = world.home.folder().to_owned();
    for number in 2..=1_001 {
        world.recorded(number, &top);
    }
    world.recorded(1_002, &below);
    // One of another node is a folder of its own there.
    let other = world.declare("other", (CLIENTS, "clients"), None);
    let node = NodeId::new(at(0), [0x31; RANDOM_BYTES]);
    world.recorded_on(node, 1_003, &other);
    let filled = |watching: &Watching| {
        assert_eq!(
            watching.registry().repositories(),
            std::slice::from_ref(&shop),
            "{RULE}"
        );
        assert!(
            matches!(read(&world.hive()), Found::Kept(kept) if kept.checkouts.contains_key(&shop))
        );
    };
    // The first start of this build, which has nothing to say.
    filled(&world.start());

    let long = "x".repeat(FILE_MOST + 1);
    for broken in [
        "{",
        "{\"version\":2,\"checkouts\":[]}",
        "secret-word",
        &long,
    ] {
        std::fs::write(world.file(), broken).expect("the file");
        let (mut watching, lines) = world.start_on_disk();
        let said = lines.taken();
        assert!(
            said.contains(CHECKOUTS_FILE) && said.lines().count() == 1,
            "{said}"
        );
        assert!(!said.contains("secret"), "{said}");
        world.scan(&mut watching);
        filled(&watching);
        let aside = std::fs::read_to_string(world.hive().join(ASIDE_FILE));
        assert!(
            aside.expect("the file is set aside") == broken,
            "{RULE}, and not {said}"
        );
    }

    std::fs::remove_file(world.file()).expect("the file goes");
    // A folder where the file is written first.
    let beside = world.file().with_extension("json.new");
    std::fs::create_dir_all(beside.join("held")).expect("a folder");
    let (mut watching, lines) = world.start_on_disk();
    for _ in 0..3 {
        world.scan(&mut watching);
    }
    let said = lines.taken();
    assert_eq!(said.matches("are not kept").count(), 1, "{said}");
    std::fs::remove_dir_all(&beside).expect("the folder goes");
    world.scan(&mut watching);
    filled(&watching);

    // A file that stands is whole until the next one is.
    std::fs::create_dir_all(beside.join("held")).expect("a folder");
    given(&watching, &session(id(CLIENTS), at(1)), &other);
    world.scan(&mut watching);
    assert_eq!(world.kept(), std::slice::from_ref(&shop), "{RULE}");
    std::fs::remove_dir_all(&beside).expect("the folder goes");
    world.scan(&mut watching);
    assert_eq!(world.kept(), [other, shop.clone()]);
}

/// More checkouts than a start reads are not written, and the file stays as it was.
#[test]
fn a_file_larger_than_a_start_reads_is_not_written() {
    let world = World::new("kept-large");
    let one = world.home.folder().join("shop");
    world.keep(&[&one]);
    let name = "x".repeat(200);
    let many = (0..FILE_MOST / 200).map(|number| (one.join(format!("{name}{number}")), at(0)));
    let refused = super::write(&world.hive(), &of(many.collect())).expect_err("it is too large");
    assert!(
        refused.to_string().contains("more than the file takes"),
        "{refused}"
    );
    assert_eq!(world.kept(), [one], "{RULE}");
}

/// A file that another program has open is not written, and no scan waits for that program.
#[cfg(windows)]
#[test]
fn a_file_that_another_program_has_open_is_written_later() {
    let world = World::new("kept-open");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    world.keep(&[]);
    let opened = std::fs::File::open(world.file()).expect("the file");
    let (mut watching, lines) = world.start_on_disk();
    given(&watching, &session(id(SHOP), at(1)), &shop);
    world.scan(&mut watching);
    assert_eq!(world.kept(), Vec::<PathBuf>::new(), "{RULE}");
    assert!(lines.taken().contains("are not kept"), "{RULE}");
    drop(opened);
    world.scan(&mut watching);
    assert_eq!(world.kept(), [shop], "{RULE}");
}

/// Makes the file one that cannot be read until what it gives is dropped.
#[cfg(windows)]
fn held(file: &Path) -> impl Drop + use<> {
    use std::os::windows::fs::OpenOptionsExt as _;
    struct Held(#[expect(dead_code, reason = "the handle is what holds")] std::fs::File);
    impl Drop for Held {
        fn drop(&mut self) {}
    }
    let mut options = std::fs::OpenOptions::new();
    Held(
        options
            .read(true)
            .share_mode(0)
            .open(file)
            .expect("the file"),
    )
}

/// Makes the file one that cannot be read until what it gives is dropped.
#[cfg(unix)]
fn held(file: &Path) -> impl Drop + use<> {
    use std::os::unix::fs::PermissionsExt as _;
    struct Held(PathBuf);
    impl Drop for Held {
        fn drop(&mut self) {
            let readable = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&self.0, readable).expect("the file");
        }
    }
    let none = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(file, none).expect("the file");
    Held(file.to_owned())
}

/// A file that another program holds at the start may name a checkout that lost its project file. Nothing is
/// written over it, and the first scan that reads it brings the wait back.
#[test]
fn a_file_that_cannot_be_read_for_a_moment_is_not_written_over() {
    let world = World::new("kept-held");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    let other = world.declare("other", (CLIENTS, "clients"), None);
    world.keep(&[&shop, &other]);
    std::fs::remove_file(shop.join(".hive").join("project.toml")).expect("the file goes");
    let holds = held(&world.file());
    (world.clock).advance(Span::from_millis(60_000).expect("a minute"));
    let (mut watching, lines) = world.start_on_disk();
    let of_shop = session(id(SHOP), at(1));
    given(&watching, &session(id(CLIENTS), at(1)), &other);
    for _ in 0..3 {
        world.scan(&mut watching);
    }
    // Nobody knows whether the file of the checkout is lost, nor whether a project that a file declares has the
    // place that it had.
    let nobody_knows = OfRoutes::Waits(Why::Unknown {
        file: world.file().display().to_string(),
    });
    let nowhere = world.home.folder().to_owned();
    for project in [id(SHOP), id(CLIENTS), ids().unfiled] {
        for folder in [&shop, &other, &nowhere] {
            let given = given(&watching, &session(project, at(1)), folder);
            assert_eq!(given, nobody_knows, "{RULE}");
        }
    }
    let said = lines.taken();
    assert_eq!(said.matches("cannot be read").count(), 1, "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
    drop(holds);
    assert_eq!(world.kept(), [other.clone(), shop.clone()], "{RULE}");

    let said = world
        .scan(&mut watching)
        .expect("the files are asked again");
    assert!(said.contains("names 2 checkouts"), "{said}");
    let elsewhere = session(ids().unfiled, at(1));
    assert_eq!(tier(given(&watching, &elsewhere, &nowhere)), Tier::Standard);
    let of_other = session(id(CLIENTS), at(1));
    assert_eq!(tier(given(&watching, &of_other, &other)), Tier::Standard);
    assert_eq!(given(&watching, &of_shop, &shop), unknown(&shop), "{RULE}");
    world.scan(&mut watching);
    // The other one came with a session while the file did not read, and is a checkout since before.
    let Found::Kept(kept) = read(&world.hive()) else {
        panic!("the file reads: {RULE}");
    };
    assert_eq!(
        kept.checkouts,
        BTreeMap::from([(other, at(0)), (shop, at(0))])
    );
}

/// Work that waited for a file that could not be read is asked for again once it reads, also where it names no
/// checkout that is new.
#[test]
fn a_file_that_reads_again_and_names_nothing_new_is_news_as_well() {
    let world = World::new("kept-nothing-new");
    let other = world.declare("other", (CLIENTS, "clients"), None);
    world.keep(&[&other]);
    let holds = held(&world.file());
    let (mut watching, _) = world.start_on_disk();
    given(&watching, &session(id(CLIENTS), at(1)), &other);
    world.scan(&mut watching);
    assert_eq!(world.scan(&mut watching), None, "nothing is new");
    drop(holds);
    let said = world.scan(&mut watching).expect("work is asked for again");
    assert!(said.contains("names 1 checkouts"), "{said}");
    assert_eq!(world.scan(&mut watching), None, "and it is said once");
}

/// The disk as a Windows node spells it, on which each question about a path is noted.
struct Noted(Mutex<Vec<String>>);

impl Resolve for Noted {
    fn system(&self) -> System {
        System::Windows
    }
    fn resolve(&self, folder: &Folder) -> Resolution {
        panic!("{folder:?} is asked for as it is: {RULE}");
    }
    fn stands(&self, path: &str) -> Stands {
        self.0.lock().expect("the questions").push(path.to_owned());
        Stands::Nothing
    }
}

/// Neither a checkout that the file names nor a folder that the log records is asked for on another machine,
/// and the checkout stays kept. The node is a double: nothing here asks a network.
#[test]
fn nothing_on_another_machine_is_asked_for_because_of_the_file() {
    let mut world = World::new("kept-share");
    let share = PathBuf::from(r"\\server\share\shop");
    let near = PathBuf::from(r"C:\work\shop");
    world.keep(&[&share, &near]);
    let places = Arc::new(Noted(Mutex::default()));
    let asks_near_alone = || {
        let asked = std::mem::take(&mut *places.0.lock().expect("the questions"));
        assert!(
            asked.iter().any(|path| path.starts_with(r"C:\work")),
            "{asked:?}"
        );
        assert!(
            !asked.iter().any(|path| path.contains("server")),
            "{RULE}: {asked:?}"
        );
    };
    let start = |world: &World| {
        let (watching, _) = world.start_on(
            Arc::new(FilesOnDisk),
            Arc::clone(&places) as Arc<dyn Resolve>,
        );
        looked(&watching);
        watching
    };
    let watching = start(&world);
    asks_near_alone();
    assert!(locked(&watching.remembered).contains_key(&share), "{RULE}");
    drop(watching);

    std::fs::remove_file(world.file()).expect("the file goes");
    world.recorded(1, &share);
    world.recorded(2, &near);
    let mut watching = start(&world);
    world.scan(&mut watching);
    asks_near_alone();
}

/// The disk, of which some checkouts do not answer until the sender is dropped.
struct Slow {
    checkouts: Vec<Folder>,
    answers: Mutex<Receiver<()>>,
}

impl Resolve for Slow {
    fn system(&self) -> System {
        Disk.system()
    }
    fn resolve(&self, folder: &Folder) -> Resolution {
        Disk.resolve(folder)
    }
    fn stands(&self, path: &str) -> Stands {
        let spelled = |folder: &Folder| Spelling::of(Disk.system(), folder);
        let asked = spelled(&Folder::new(path).expect("a folder"));
        if self
            .checkouts
            .iter()
            .any(|one| spelled(one).key() == asked.key())
        {
            let _ = (self.answers.lock())
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
        }
        Disk.stands(path)
    }
}

/// Places that do not answer hold up the start for no longer than the bound, nor the other checkouts for
/// longer than a scan, and they stay kept.
#[test]
fn checkouts_that_do_not_answer_hold_up_no_other_and_stay_kept() {
    let world = World::new("kept-slow");
    let slow: Vec<PathBuf> = (0..SIDE_BY_SIDE)
        .map(|number| world.home.folder().join(format!("a-slow-{number}")))
        .collect();
    for folder in &slow {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    let canonical = |folder: &PathBuf| FilesOnDisk.canonical(folder).expect("a folder");
    let slow: Vec<PathBuf> = slow.iter().map(canonical).collect();
    let quick = world.declare("quick", (SHOP, "shop"), None);
    let mut all: Vec<&Path> = slow.iter().map(PathBuf::as_path).collect();
    all.push(&quick);
    world.keep(&all);

    let (answers, waits): (Sender<()>, _) = channel();
    let places = Slow {
        checkouts: slow.iter().map(|one| text(one)).collect(),
        answers: Mutex::new(waits),
    };
    let (mut watching, lines) = world.start_on(Arc::new(FilesOnDisk), Arc::new(places));
    let said = lines.taken();
    let named = format!("{SIDE_BY_SIDE} kept checkouts did not answer");
    assert!(
        said.contains(&named) && said.contains("still to be asked: 1"),
        "{said}"
    );
    looked(&watching);
    let roots = watching.registry().repositories();
    assert_eq!(roots, std::slice::from_ref(&quick), "{RULE}");
    world.scan(&mut watching);
    let kept = world.kept();
    assert!(
        all.iter().all(|one| kept.iter().any(|kept| kept == one)),
        "{RULE}"
    );
    drop(answers);
}

/// How often the files are asked for a canonical path.
struct Counted(AtomicU64);

impl Files for Counted {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        FilesOnDisk.items(folder)
    }
    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        FilesOnDisk.stamp(file)
    }
    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        FilesOnDisk.read(file)
    }
    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.fetch_add(1, Ordering::SeqCst);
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

/// What a start asks grows with the checkouts, and not with their square.
#[test]
fn a_start_asks_for_each_checkout_a_bounded_number_of_times() {
    let world = World::new("kept-many");
    let asked = |count: usize| {
        let checkouts: Vec<PathBuf> = (0..count)
            .map(|number| world.home.folder().join(format!("many-{number}")))
            .collect();
        for checkout in &checkouts {
            std::fs::create_dir_all(checkout.join(".hive")).expect("a checkout");
        }
        let canonical = |folder: &PathBuf| FilesOnDisk.canonical(folder).expect("a folder");
        let checkouts: Vec<PathBuf> = checkouts.iter().map(canonical).collect();
        let named: Vec<&Path> = checkouts.iter().map(PathBuf::as_path).collect();
        world.keep(&named);
        let files = Arc::new(Counted(AtomicU64::new(0)));
        let (watching, _) = world.start_on(Arc::clone(&files) as Arc<dyn Files>, Arc::new(Disk));
        looked(&watching);
        assert_eq!(watching.registry().repositories().len(), count);
        files.0.load(Ordering::SeqCst)
    };
    let (few, many) = (asked(10), asked(40));
    assert!(many <= few * 5, "{few} for 10 and {many} for 40: {RULE}");
}
