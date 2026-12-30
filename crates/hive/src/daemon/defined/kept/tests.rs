use std::sync::mpsc::{Receiver, Sender, channel};

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::id::{AgentId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId};
use hive_core::name::RunName;
use hive_core::place::System;
use hive_core::place::links::Stands;
use hive_core::placement::{Placement, PlacementFields, Tier};
use hive_core::time::Duration as Span;
use hive_registry::file::{Disk as FilesOnDisk, Item, Stamp};
use hive_registry::version::SCAN_EVERY_MS;
use hive_router::enforce::files::limited;
use hive_router::rules::stood::Now;
use hive_router::rules::ways::Why;
use hive_router::shadow::decide::{Facts, request};
use hive_router::shadow::writer::OfRoutes;
use hive_store::contract::{
    Counts, Difference, MemoryStore, Page, Position, ReadError, Scope, Store as _, StoreError,
    StoreId, Stored, Writer as _,
};
use hive_store::ingest::Home;
use hive_store::ingest::places::{Disk, Resolution};
use hive_store::projections::tree::places::Place;
use hive_testkit::runner::home::Home as TestHome;
use serde_json::json;

use super::super::OfFiles;
use super::*;
use crate::daemon::diagnostics::Queue;
use crate::daemon::hub::Checkouts;
use crate::daemon::placing::files::tests::{LedAway, NoneLed};
use crate::daemon::placing::worker::limits;
use crate::daemon::placing::world::{held, link_to_folder, unlink};

mod a_link_in_its_place;
mod a_link_of_a_repository;
mod alike;
mod asked_by_the_way;
mod by_its_own_name;
mod gone_with_its_folder;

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

/// Has a daemon keep `checkout` from before its start, and asks for it by nobody.
pub(in crate::daemon::defined) fn keeps(remembered: &Remembered, checkout: &Folder) {
    let away = Away {
        from: None,
        key: Spelling::of(System::MacOs, checkout).key().to_owned(),
    };
    let path = PathBuf::from(checkout.as_str());
    Arc::make_mut(&mut locked(remembered)).insert(path, away);
}

pub(in crate::daemon::defined) const CLIENTS: u8 = 1;
pub(in crate::daemon::defined) const SHOP: u8 = 2;

/// How long a start waits for a disk that answers for each folder.
const ANSWERED: Duration = Duration::from_secs(60);

/// The folders of a test: the home of the daemon, and beside it the checkouts, by their canonical paths.
pub(in crate::daemon::defined) struct World {
    pub(in crate::daemon::defined) home: TestHome,
    pub(in crate::daemon::defined) clock: Arc<SimulatedClock>,
    store: MemoryStore,
}

impl World {
    pub(in crate::daemon::defined) fn new(name: &str) -> Self {
        let world = Self {
            home: TestHome::new(name).expect("a home of the test"),
            clock: Arc::new(SimulatedClock::new(at(0))),
            store: MemoryStore::new(StoreId::from_uuid(uuid::Uuid::nil())),
        };
        // The start of a daemon makes its home, and a scan makes none.
        std::fs::create_dir(world.hive()).expect("the home of the daemon");
        world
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

    /// Declares a project in the checkout `name`, a worktree of `main` as git lays the two out.
    pub(in crate::daemon::defined) fn worktree_of(
        &self,
        main: &Path,
        name: &str,
        project: (u8, &str),
        parent: Option<&str>,
    ) -> PathBuf {
        let admin = main.join(".git").join("worktrees").join(name);
        std::fs::create_dir_all(&admin).expect("a folder of git");
        std::fs::write(admin.join("commondir"), "../..\n").expect("a file of git");
        let names = format!("gitdir: {}\n", admin.display());
        self.write(&format!("{name}/.git"), &names);
        self.declare(name, project, parent)
    }

    /// A start of the daemon over the disk, with what it says. The disk answers for each folder, on a busy
    /// machine perhaps later than a start waits for it, so this one waits [`ANSWERED`].
    pub(in crate::daemon::defined) fn start_on_disk(&self) -> (Watching, Queue) {
        let (files, places) = (Arc::new(FilesOnDisk), Arc::new(Disk));
        self.start_within(files, places, Box::new(self.store.reader()), ANSWERED)
    }

    /// A start of the daemon over `files` and `places`, with what it says.
    fn start_on(&self, files: Arc<dyn Files>, places: Arc<dyn Resolve>) -> (Watching, Queue) {
        self.start_with(files, places, Box::new(self.store.reader()))
    }

    /// A start of the daemon over a disk of which `places` says what stands at a path, to the files as well.
    fn start_by(&self, places: Arc<dyn Resolve>) -> (Watching, Queue) {
        self.start_on(Arc::new(By(Arc::clone(&places))), places)
    }

    /// A start of the daemon that takes from `reader` what the log says.
    fn start_with(
        &self,
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
        reader: Box<dyn Reader>,
    ) -> (Watching, Queue) {
        self.start_within(files, places, reader, WITHIN)
    }

    /// A start of the daemon that waits `within` at the most for the folders that it asks for.
    fn start_within(
        &self,
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
        reader: Box<dyn Reader>,
        within: Duration,
    ) -> (Watching, Queue) {
        let (said, lines) = Diagnostics::new();
        let clock = Arc::clone(&self.clock) as Arc<dyn Clock>;
        let watching = Watching::load(&self.hive(), ids(), clock, files, places, None);
        let mut watching = watching.keeping(&said, || reader);
        watching.keeping.as_mut().expect("it keeps them").within = within;
        watching.known();
        (watching, lines)
    }

    /// A start that has nothing to say, and its first scan.
    pub(in crate::daemon::defined) fn start(&self) -> Watching {
        let (mut watching, lines) = self.start_on_disk();
        self.scan(&mut watching);
        assert_eq!(lines.taken(), "", "{RULE}");
        watching
    }

    /// A start that says once that `count` kept checkouts cannot be read, of which `first` is the first, and its
    /// first scan.
    fn start_without(&self, count: usize, first: &Path) -> Watching {
        let (mut watching, lines) = self.start_on_disk();
        self.scan(&mut watching);
        let said = lines.taken();
        let names = format!("the first of them {}.", first.display());
        assert!(
            said.contains(&format!("{count} kept checkouts cannot be read")),
            "{said}"
        );
        assert!(said.contains(&names) && said.lines().count() == 1, "{said}");
        watching
    }

    /// The checkouts that the file names.
    pub(in crate::daemon::defined) fn kept(&self) -> Vec<PathBuf> {
        match read(&self.hive()) {
            Found::Kept(kept) => kept.checkouts.into_keys().collect(),
            _ => panic!("the file reads: {RULE}"),
        }
    }

    /// Writes a file that names `checkouts`, each one since the first minute and of no project that is known.
    fn keep(&self, checkouts: &[&Path]) {
        let checkouts = checkouts.iter().map(|one| ((*one).to_owned(), at(0)));
        super::write(&self.hive(), &of(checkouts.collect()), &|| true)
            .expect("the file is written");
    }

    pub(in crate::daemon::defined) fn scan(&self, watching: &mut Watching) -> Option<String> {
        (self.clock).advance(Span::from_millis(SCAN_EVERY_MS).expect("an interval"));
        watching.scan().map(|(_, said)| said)
    }

    /// The hub says that no session is filed under no project, and once more a little over thirty days later, each time
    /// before a scan.
    fn thirty_days_pass(&self, watching: &mut Watching) {
        for _ in 0..2 {
            assert!(watching.asks_for_the_unfiled(), "{RULE}");
            watching.hears(&[]);
            (self.clock).advance(Span::from_millis(SCAN_EVERY_MS).expect("an interval"));
            // What it asks for on other threads finds the folders as they stand now.
            let (_, looks) = watching.scan_and_ask();
            assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
            let days = Span::from_millis(RESUMED_WITHIN_MS).expect("thirty days");
            (self.clock).advance(days);
        }
    }

    /// The log records that a session was in `folder` on this node.
    fn recorded(&mut self, number: u16, folder: &Path) {
        self.recorded_on(ids().node, number, (folder, Some(folder)));
    }

    fn recorded_on(
        &mut self,
        node: NodeId,
        number: u16,
        (folder, resolved): (&Path, Option<&Path>),
    ) {
        let text = |folder: &Path| folder.to_str().expect("a text").to_owned();
        let (folder, resolved) = (text(folder), resolved.map(text));
        let system = serde_json::to_value(Disk.system()).expect("a system");
        let event = json!({
            "id": format!("01b90000-0000-7000-8ffd-{number:012}"),
            "at": at(0), "node": node, "source": "hive",
            "run": null, "agent": null, "session": null, "turn": null, "actor": null,
            "kind": "workspace.recorded", "version": 1,
            "data": {"workspace": Folder::new(folder.clone()).expect("a folder").workspace(node),
                "system": system, "folder": folder, "resolved": resolved,
                "source": null, "checkout": null, "repository": null},
        });
        self.store
            .append(vec![event.to_string()])
            .expect("the log takes the record");
    }
}

/// A session names its folder as its harness spells it, through a link here, and its id is made of that. The daemon
/// asks where that spelling leads now, so a link that was turned since leads elsewhere, and one that is gone leads
/// nowhere. A folder of another node, one that did not resolve then, and one that no record names lead nowhere too.
/// So does one that had no link on its way: one that is there now took its place. That holds in whichever way the
/// harness wrote it, and a folder whose name got another case since is the same folder, where the system knows no case.
#[test]
fn a_folder_of_the_log_leads_where_the_disk_says_now() {
    let mut world = World::new("kept-led");
    let [work, away] = ["work", "away"].map(|name| {
        world.write(&format!("{name}/a.txt"), "");
        world.home.folder().join(name)
    });
    let [link, other, unresolved, unknown, taken] =
        ["link", "other", "unresolved", "unknown", "taken"]
            .map(|name| world.home.folder().join(name));
    for link in [&link, &other, &unresolved, &unknown, &taken] {
        link_to_folder(&work, link);
    }
    let here = ids().node;
    let node = NodeId::new(at(0), [0x77; RANDOM_BYTES]);
    world.recorded_on(here, 1, (&link, Some(&work)));
    world.recorded_on(node, 2, (&other, Some(&work)));
    world.recorded_on(here, 3, (&unresolved, None));
    world.recorded(4, &taken);
    // As the system spells the folder, and with its name in capitals.
    let spelled_of = |folder: &Path| {
        let there = Disk.resolve(&text(folder)).resolved.expect("it stands");
        PathBuf::from(there.as_str())
    };
    let in_capitals = |folder: &Path| {
        let name = folder.file_name().and_then(|name| name.to_str());
        folder.with_file_name(name.expect("a name").to_uppercase())
    };
    let stood = spelled_of(&away).with_file_name("taken");
    let [shouted, renamed] = [&work, &away].map(|folder| in_capitals(&spelled_of(folder)));
    let shouted_taken = in_capitals(&stood);
    let [slashed, slashed_taken] =
        [&spelled_of(&work), &stood].map(|folder| PathBuf::from(format!("{}/", folder.display())));
    world.recorded_on(here, 5, (&shouted, Some(&spelled_of(&work))));
    world.recorded_on(here, 6, (&renamed, Some(&renamed)));
    world.recorded_on(here, 7, (&shouted_taken, Some(&stood)));
    world.recorded_on(here, 8, (&slashed, Some(&spelled_of(&work))));
    world.recorded_on(here, 9, (&slashed_taken, Some(&stood)));
    let (watching, _said) = world.start_on_disk();
    let grounds = watching.grounds(None);
    let log = world.store.reader();
    let spelled = |folder: &Path, log: Option<&dyn Reader>| {
        grounds.spelled((id(1), here), text(folder).workspace(here), log)
    };
    let key = |folder: &Path| {
        let folder = Disk.resolve(&text(folder)).resolved.expect("it stands");
        Some(Spelling::of(Disk.system(), &folder).key().to_owned())
    };
    assert_eq!(spelled(&link, Some(&log)), key(&work));
    assert_eq!(spelled(&link, None), None, "without the log");
    let taken = [&taken, &shouted_taken, &slashed_taken];
    for no in [&other, &unresolved, &unknown].into_iter().chain(taken) {
        assert_eq!(spelled(no, Some(&log)), None, "{}", no.display());
    }
    assert_eq!(spelled(&slashed, Some(&log)), key(&work));
    for (named, folder) in [(&shouted, &work), (&renamed, &away)] {
        // Where the system tells the case apart, no folder stands there.
        let leads = named.exists().then(|| key(folder)).flatten();
        assert_eq!(spelled(named, Some(&log)), leads, "{}", named.display());
    }
    unlink(&link);
    link_to_folder(&away, &link);
    assert_eq!(spelled(&link, Some(&log)), key(&away));
    unlink(&link);
    assert_eq!(spelled(&link, Some(&log)), None, "it is gone");
}

/// Checkouts of which none is gone, each since its time.
pub(in crate::daemon::defined) fn timed(
    checkouts: BTreeMap<PathBuf, Timestamp>,
) -> BTreeMap<PathBuf, Times> {
    let timed = checkouts.into_iter();
    timed
        .map(|(one, since)| (one, Times::from(since)))
        .collect()
}

/// Checkouts and nothing else.
fn of(checkouts: BTreeMap<PathBuf, Timestamp>) -> Contents {
    Contents::of(timed(checkouts), Arc::default(), VecDeque::new())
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
    asked(&*watching.checkouts(None), facts, checkout)
}

/// What `checkouts` give a session in `checkout`: what a daemon asks from its start to its end.
pub(in crate::daemon::defined) fn asked(
    checkouts: &dyn Checkouts,
    facts: &Facts,
    checkout: &Path,
) -> OfRoutes {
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

/// A checkout is gone where its folder is and the folder above it is there, and leaves the file thirty days later. It
/// stays where that one is gone too, as on a drive that is away.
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
    assert_eq!(kept(), both, "{RULE}");
    world.thirty_days_pass(&mut watching);
    assert_eq!(kept(), std::slice::from_ref(&far), "{RULE}");
    drop(watching);

    // A start without the drive keeps it, and it is a checkout again once it is asked for after the drive came
    // back, or once a session starts there.
    let mut watching = world.start_without(1, &far);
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
    world.thirty_days_pass(&mut watching);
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

/// The files of a disk of which these places say what stands at a path.
struct By(Arc<dyn Resolve>);

impl By {
    fn asked<'a>(&self, path: &'a Path) -> io::Result<&'a Path> {
        match self.0.stands(text(path).as_str()) {
            Stands::Other => Err(io::ErrorKind::TimedOut.into()),
            Stands::Nothing => Err(io::ErrorKind::NotFound.into()),
            Stands::Folder | Stands::File | Stands::Link(_) => Ok(path),
        }
    }
}

impl Files for By {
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
        FilesOnDisk.canonical(self.asked(path)?)
    }
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        FilesOnDisk.entries(folder)
    }
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        FilesOnDisk.standing(self.asked(path)?)
    }
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        FilesOnDisk.read_here(file)
    }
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
    world.recorded_on(node, 1_003, (&other, Some(&other)));
    // One that did not resolve when it was recorded is not asked for.
    let unresolved = world.declare("unresolved", (CLIENTS, "clients"), None);
    world.recorded_on(ids().node, 1_004, (&unresolved, None));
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
    // The first start of this build says that the home has no file, once.
    let (mut watching, lines) = world.start_on_disk();
    for _ in 0..2 {
        world.scan(&mut watching);
    }
    let said = lines.taken();
    assert!(
        said.contains("the home has no") && said.lines().count() == 1,
        "{said}"
    );
    filled(&watching);
    drop(watching);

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
    let refused =
        super::write(&world.hive(), &of(many.collect()), &|| true).expect_err("it is too large");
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
    let nobody_knows = OfRoutes::Waits(Why::Forgotten {
        file: world.file().display().to_string(),
    });
    let nowhere = world.home.folder().to_owned();
    for project in [id(SHOP), id(CLIENTS), ids().unfiled] {
        for folder in [&shop, &other, &nowhere] {
            let given = given(&watching, &session(project, at(1)), folder);
            assert_eq!(given, nobody_knows, "{RULE}");
            let waits = placed(&watching, project, folder);
            assert_eq!(waits.as_ref(), Some(&nobody_knows), "{RULE}");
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
        kept.places.declared,
        BTreeMap::from([(other.clone(), id(CLIENTS))])
    );
    assert_eq!(
        kept.checkouts,
        timed(BTreeMap::from([(other, at(0)), (shop, at(0))]))
    );
}

/// The daemon finds the unread file gone, or broken, at a later scan. Work waits no more, the checkouts come from
/// the log, and a broken file is set aside.
#[test]
fn a_file_that_could_not_be_read_and_is_gone_or_broken_later_ends_the_wait() {
    for broken in [false, true] {
        let mut world = World::new("kept-held-broken");
        let shop = world.declare("shop", (SHOP, "shop"), None);
        world.keep(&[&shop]);
        world.recorded(1, &shop);
        let holds = held(&world.file());
        let (mut watching, _) = world.start_on_disk();
        let of_nobody = session(id(CLIENTS), at(1));
        let nowhere = world.home.folder().to_owned();
        let waits = given(&watching, &of_nobody, &nowhere);
        assert!(matches!(waits, OfRoutes::Waits(_)), "{RULE}: {waits:?}");
        drop(holds);
        if broken {
            std::fs::write(world.file(), "{").expect("the file");
        } else {
            std::fs::remove_file(world.file()).expect("the file goes");
        }
        let said = world.scan(&mut watching).expect("work is asked for again");
        assert!(said.contains("taken from the log"), "{said}");
        assert_eq!(tier(given(&watching, &of_nobody, &nowhere)), Tier::Standard);
        assert_eq!(world.kept(), [shop], "{RULE}");
        assert_eq!(world.hive().join(ASIDE_FILE).exists(), broken, "{RULE}");
    }
}

/// A file that names no checkouts and cannot be set aside is not written over.
#[test]
fn a_broken_file_that_cannot_be_set_aside_stays_as_it_is() {
    let world = World::new("kept-aside");
    std::fs::create_dir_all(world.hive().join(ASIDE_FILE).join("held")).expect("a folder");
    std::fs::write(world.file(), "{").expect("the file");
    let (mut watching, lines) = world.start_on_disk();
    for _ in 0..3 {
        world.scan(&mut watching);
    }
    let there = std::fs::read_to_string(world.file()).expect("the file");
    assert_eq!(there, "{", "{RULE}");
    let said = lines.taken();
    assert_eq!(said.matches("are not kept").count(), 1, "{said}");
    std::fs::remove_dir_all(world.hive().join(ASIDE_FILE)).expect("the folder goes");
    world.scan(&mut watching);
    assert_eq!(world.kept(), Vec::<PathBuf>::new());
}

/// What another daemon wrote into its own file.
const OF_ANOTHER: &str = "the checkouts of another daemon";

/// A home that goes under the daemon at each look that the scan takes at it, where `another` with another home at its
/// path by then: before a broken file is set aside, before the file is written beside its place, and before it is
/// moved onto it. Nothing of the daemon is at the path after it.
fn a_home_goes_at_each_look(another: bool) {
    use std::sync::atomic::AtomicUsize;
    for broken in [false, true] {
        let looks = 2 + usize::from(broken);
        for stood in 0..=looks {
            let case = format!("broken: {broken}, it stood at {stood} looks");
            let world = World::new("kept-gone");
            let (home, away) = (world.hive(), world.home.folder().join("away"));
            if broken {
                std::fs::write(world.file(), "{").expect("a file that was cut");
            }
            let (watching, said) = world.start_on_disk();
            drop(said.taken());
            let looked = Arc::new(AtomicUsize::new(0));
            let (seen, at) = (Arc::clone(&looked), home.clone());
            let mut watching = watching.while_stands(Arc::new(move || {
                let look = seen.fetch_add(1, Ordering::SeqCst);
                if look == stood {
                    std::fs::rename(&at, &away).expect("the home goes");
                    if another {
                        std::fs::create_dir(&at).expect("another home");
                        std::fs::write(at.join(CHECKOUTS_FILE), OF_ANOTHER).expect("its file");
                    }
                }
                look < stood
            }));
            world.scan(&mut watching);
            let looked = looked.load(Ordering::SeqCst);
            assert_eq!(said.taken(), "", "{case}: its end is said elsewhere");
            if stood == looks {
                assert_eq!(looked, looks, "{case}");
                assert_eq!(world.kept(), Vec::<PathBuf>::new(), "{case}");
                continue;
            }
            assert!(looked > stood, "{case}");
            if another {
                let left = std::fs::read_dir(&home).expect("the home of another");
                let left: Vec<_> = left.flatten().map(|one| one.file_name()).collect();
                assert_eq!(left, [CHECKOUTS_FILE], "{case}");
                let text = std::fs::read_to_string(world.file()).expect("its file");
                assert_eq!(text, OF_ANOTHER, "{case}");
            } else {
                assert!(!home.exists(), "{case}: nothing is made at the path");
            }
        }
    }
}

#[test]
fn a_home_that_is_gone_is_not_made_again_for_the_checkouts() {
    a_home_goes_at_each_look(false);
}

#[test]
fn the_checkouts_of_another_home_at_the_path_stay_as_they_are() {
    a_home_goes_at_each_look(true);
}

/// A file that goes while the daemon runs is written again, with what it held.
#[test]
fn a_file_that_goes_while_the_daemon_runs_is_written_again() {
    let world = World::new("kept-deleted");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    let of_shop = session(id(SHOP), at(1));
    let mut watching = world.start();
    given(&watching, &of_shop, &shop);
    world.scan(&mut watching);
    std::fs::remove_file(shop.join(".hive").join("project.toml")).expect("the file goes");
    std::fs::remove_file(world.file()).expect("the file goes");
    world.scan(&mut watching);
    let Found::Kept(kept) = read(&world.hive()) else {
        panic!("the file is there again: {RULE}");
    };
    assert_eq!(kept.places.declared.get(&shop).copied(), Some(id(SHOP)));
    drop(watching);
    let watching = world.start();
    assert_eq!(given(&watching, &of_shop, &shop), gone("shop"), "{RULE}");
}

/// The drive of a checkout is away at a start. Work in the checkout waits, and so does work of its project
/// elsewhere, by the project that its file declared last, also where the file had gone before. Other work does
/// not. Once the drive is back the work is placed by the files there.
#[test]
fn work_waits_for_a_kept_checkout_whose_drive_is_away() {
    for lost in [false, true] {
        let world = World::new("kept-away");
        let far = world.declare("drive/x/far", (SHOP, "shop"), None);
        world.write(
            "drive/x/far/.hive/router.toml",
            "[default]\ntier = \"max\"\n",
        );
        let of_shop = session(id(SHOP), at(1));
        let mut watching = world.start();
        assert_eq!(tier(given(&watching, &of_shop, &far)), Tier::Max);
        // One whose file names the project for unfiled work holds none of it up elsewhere.
        let odd = format!("id = \"{}\"\nname = \"odd\"\n", ids().unfiled);
        world.write("drive/x/odd/.hive/project.toml", &odd);
        given(&watching, &of_shop, &far.with_file_name("odd"));
        world.scan(&mut watching);
        assert_eq!(world.kept().len(), 2);
        if lost {
            std::fs::remove_file(far.join(".hive").join("project.toml")).expect("the file goes");
            world.scan(&mut watching);
        }
        drop(watching);
        let drive = world.home.folder().join("drive");
        let away = world.home.folder().join("away");
        std::fs::rename(&drive, &away).expect("the drive goes");

        // The file that a start without the drive writes still says the project.
        drop(world.start_without(2, &far));
        let mut watching = world.start_without(2, &far);
        let nowhere = world.home.folder().to_owned();
        let unfiled = session(ids().unfiled, at(9));
        for (facts, folder) in [(&of_shop, &far), (&of_shop, &nowhere), (&unfiled, &far)] {
            assert_eq!(given(&watching, facts, folder), unknown(&far), "{RULE}");
            let waits = placed(&watching, facts.project, folder);
            assert_eq!(waits, Some(unknown(&far)), "{RULE}");
        }
        for project in [ids().unfiled, id(CLIENTS)] {
            let given = given(&watching, &session(project, at(9)), &nowhere);
            assert_eq!(tier(given), Tier::Standard, "{RULE}");
        }

        std::fs::rename(&away, &drive).expect("the drive is back");
        (world.clock).advance(Span::from_millis(60_000).expect("a minute"));
        let (_, looks) = watching.scan_and_ask();
        assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
        let given = given(&watching, &of_shop, &far);
        if lost {
            assert_eq!(given, gone("shop"), "{RULE}");
        } else {
            assert_eq!(tier(given), Tier::Max);
        }
    }
}

/// A checkout without its project file gave no answer yet since the start, and one that stands below it did, as a session
/// started there. That one is nearer, so work in it goes by its own files. Work in the other one waits.
#[test]
fn work_in_a_checkout_below_one_that_is_away_does_not_wait_for_that() {
    let world = World::new("kept-away-above");
    let outer = world.declare("drive/outer", (SHOP, "shop"), None);
    let inner = world.declare("drive/outer/inner", (CLIENTS, "clients"), None);
    let of_shop = session(id(SHOP), at(1));
    let of_clients = session(id(CLIENTS), at(1));
    let mut watching = world.start();
    given(&watching, &of_shop, &outer);
    given(&watching, &of_clients, &inner);
    world.scan(&mut watching);
    std::fs::remove_file(project_file(&outer)).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(world.kept(), [outer.clone(), inner.clone()], "{RULE}");
    drop(watching);
    let drive = world.home.folder().join("drive");
    let away = world.home.folder().join("away");
    std::fs::rename(&drive, &away).expect("the drive goes");
    let watching = world.start_without(2, &outer);
    assert_eq!(given(&watching, &of_clients, &inner), unknown(&inner));
    std::fs::rename(&away, &drive).expect("the drive is back");
    let of_inner = given(&watching, &of_clients, &inner);
    assert_eq!(tier(of_inner), Tier::Standard, "{RULE}");
    let policies = watching.checkouts(None).policies();
    let of_outer = policies.policy(&of_shop, Some(&text(&outer)));
    assert_eq!(of_outer, unknown(&outer), "the premise: {RULE}");
}

/// A kept checkout whose folder went while no daemon ran leaves the file as one does that goes while it runs. Where the
/// daemon learns it later, it says so, and the work of a project that waited is asked for again.
#[test]
fn a_kept_checkout_that_went_without_a_daemon_leaves_the_file() {
    let world = World::new("kept-went");
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    let near = world.declare("near", (CLIENTS, "clients"), None);
    let kept = [(&near, id(CLIENTS)), (&far, id(SHOP))];
    let mut places = Places::default();
    places.declared = BTreeMap::from(kept.map(|(checkout, project)| (checkout.clone(), project)));
    let checkouts = BTreeMap::from(kept.map(|(checkout, _)| (checkout.clone(), at(0))));
    let contents = Contents::of(timed(checkouts), Arc::new(places), VecDeque::new());
    super::write(&world.hive(), &contents, &|| true).expect("the file is written");
    std::fs::remove_dir_all(&near).expect("the checkout goes");
    let drive = far.parent().expect("the drive").to_owned();
    std::fs::remove_dir_all(&drive).expect("the drive goes");
    let mut watching = world.start_without(1, &far);
    assert_eq!(world.kept().len(), 2, "{RULE}");
    assert_eq!(world.scan(&mut watching), None, "a start has no news of it");
    world.thirty_days_pass(&mut watching);
    assert_eq!(world.kept(), std::slice::from_ref(&far), "{RULE}");

    let nowhere = world.home.folder().to_owned();
    let of_shop = session(id(SHOP), at(1));
    assert_eq!(
        given(&watching, &of_shop, &nowhere),
        unknown(&far),
        "{RULE}"
    );
    std::fs::create_dir_all(&drive).expect("the drive is back");
    (world.clock).advance(Span::from_millis(60_000).expect("a minute"));
    let (first, looks) = watching.scan_and_ask();
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    let said = first.map(|(_, said)| said);
    let said = (said.or_else(|| world.scan(&mut watching))).expect("work is asked for again");
    assert!(said.contains("1 kept checkouts are gone"), "{said}");
    assert_eq!(tier(given(&watching, &of_shop, &nowhere)), Tier::Standard);
    world.scan(&mut watching);
    world.thirty_days_pass(&mut watching);
    assert_eq!(world.kept(), Vec::<PathBuf>::new(), "{RULE}");
}

/// The place of a session in `folder`, as the tree has it from what the disk says.
pub(in crate::daemon::defined) fn place(folder: &Path) -> Place {
    let folder = text(folder);
    let found = Disk.resolve(&folder);
    Place {
        node: ids().node,
        key: folder.as_str().to_owned(),
        workspace: folder.workspace(ids().node),
        folder,
        resolved: found.resolved.is_some(),
        checkout: found.checkout,
        repository: found.repository,
    }
}

/// Why a worker and a launch of `project` wait in `folder` now, or `None` where the router places them.
pub(in crate::daemon::defined) fn placed(
    watching: &Watching,
    project: ProjectId,
    folder: &Path,
) -> Option<OfRoutes> {
    let stands = watching.grounds(None).stands(Some(&place(folder)));
    let now = watching.clock.now();
    let ways = stands.ways(project, Some(now));
    ways.waits.clone().map(OfRoutes::Waits)
}

/// A call of a worker is asked by the checkout of its session as a launch is, also once that lost its project file,
/// after a restart as well. It knows since when the folder is a checkout, by the time that the home keeps.
#[test]
fn a_call_of_a_worker_knows_a_checkout_that_lost_its_file_and_since_when_it_is_one() {
    let world = World::new("kept-lost-worker");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    std::fs::create_dir(shop.join(".git")).expect("a folder of git");
    let of = |watching: &Watching| {
        let stands = watching.grounds(None).stands(Some(&place(&shop)));
        let [near] = stands.roots.as_slice() else {
            panic!("one checkout: {:?}: {RULE}", stands.roots);
        };
        let of = Origin::Root(Root::Repository(shop.clone()));
        assert_eq!(near.root, of, "{RULE}");
        (project::project_of(&stands.snapshot, &of), near.since)
    };
    let mut watching = world.start();
    let came = world.clock.now();
    assert_eq!(of(&watching), (Some(id(SHOP)), Some(came)), "{RULE}");
    world.scan(&mut watching);
    std::fs::remove_file(shop.join(".hive").join("project.toml")).expect("the file goes");
    world.scan(&mut watching);
    assert_eq!(of(&watching), (None, Some(came)), "{RULE}");
    drop(watching);
    let watching = world.start();
    assert_eq!(of(&watching), (None, Some(came)), "{RULE}");
}

/// Nobody was in the main checkout yet, and its worktree names no parent for the shop. By each way on which the
/// registry gets the worktree it gets the main checkout as well, to whose file the other one gives way. So the first
/// place that is kept is the one below the clients, and the words before a launch go by it too.
#[test]
fn a_worktree_comes_with_its_main_checkout_which_nobody_met() {
    for by in ["a session", "a worker", "the file", "the log", "the words"] {
        let mut world = World::new("kept-unmet");
        let pin = "[default]\ntier = \"fast\"\n";
        world.write("hive-home/projects/clients/router.toml", pin);
        let project = format!("id = \"{}\"\n", id(CLIENTS));
        world.write("hive-home/projects/clients/project.toml", &project);
        let main = world.declare("main", (SHOP, "shop"), Some("clients"));
        let tree = world.worktree_of(&main, "tree", (SHOP, "shop"), None);
        let of_shop = session(id(SHOP), at(1));
        if by == "the words" {
            let files = OfFiles::read(&world.hive(), ids(), &FilesOnDisk, None);
            let files = files.with_the_checkout_of(&text(&tree), &FilesOnDisk);
            let of = (files.snapshot(), request(&of_shop));
            let words = files.policy(&of.0, &of.1, &text(&tree));
            assert_eq!(tier(words), Tier::Fast, "{by}: {RULE}");
            continue;
        }
        match by {
            "the file" => world.keep(&[&tree]),
            "the log" => world.recorded(1, &tree),
            _ => {}
        }
        let (mut watching, _) = world.start_on_disk();
        match by {
            "a session" => assert_eq!(tier(given(&watching, &of_shop, &tree)), Tier::Fast),
            "a worker" => assert_eq!(placed(&watching, id(SHOP), &tree), None, "{by}: {RULE}"),
            _ => {}
        }
        world.scan(&mut watching);
        // Another thread may ask for the places between the two, so the main checkout comes first.
        let came = watching.registry().repositories();
        assert_eq!(came, [main.clone(), tree.clone()], "{by}: {RULE}");
        assert_eq!(world.kept(), [main, tree.clone()], "{by}: {RULE}");
        let places = watching.moves.see(&watching.current());
        let stood = places.stood.get(&id(SHOP)).expect("a place");
        assert_eq!(stood.above, [id(CLIENTS)], "{by}: {RULE}");
        assert_eq!(watching.moves.page(at(9)).items, [], "{by}: {RULE}");
        assert_eq!(tier(given(&watching, &of_shop, &tree)), Tier::Fast, "{by}");
    }
}

/// A node on which git names a repository on another machine for each folder.
struct OfAnother(Folder);

impl Resolve for OfAnother {
    fn system(&self) -> System {
        LedAway.system()
    }
    fn resolve(&self, folder: &Folder) -> Resolution {
        Resolution {
            repository: Some(self.0.clone()),
            ..LedAway.resolve(folder)
        }
    }
    fn stands(&self, path: &str) -> Stands {
        LedAway.stands(path)
    }
}

/// A session can have its worktree name a main checkout on another machine, which the daemon does not ask for then. The
/// worktree is read alone.
#[test]
fn a_main_checkout_on_another_machine_is_not_asked_for() {
    let world = World::new("kept-main-led-away");
    let main = world.declare("main", (SHOP, "shop"), Some("clients"));
    let tree = world.worktree_of(&main, "tree", (SHOP, "shop"), None);
    let led = world.home.folder().join("led").join("main").join(".git");
    let places = Arc::new(OfAnother(text(&led)));
    let (watching, _) = world.start_on(Arc::new(NoneLed), places);
    let _ = watching.checkouts(None).below(&text(&tree));
    assert_eq!(watching.registry().repositories(), [tree], "{RULE}");
}

/// A run is filed for good. The file of the worktree gives the shop another id, and it gives way to the one of the main
/// checkout, in which nobody was yet: so the first session is one of the project that this one declares.
#[test]
fn the_first_session_in_a_worktree_is_filed_as_its_main_checkout_says() {
    let world = World::new("kept-unmet-filed");
    let project = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &project);
    let main = world.declare("main", (SHOP, "shop"), Some("clients"));
    let tree = text(&world.worktree_of(&main, "tree", (3, "shop"), Some("clients")));
    let (watching, _) = world.start_on_disk();
    let declared = watching.checkouts(None).below(&tree).expect("a checkout");
    let spelled = Spelling::of(Disk.system(), &tree);
    let filed = declared.declared(ids().node, &spelled);
    assert_eq!(filed, Some(id(SHOP)), "{RULE}");
}

/// A question may come after a checkout was read and before anybody noted it. It is one that came later than each
/// session, and none of theirs.
#[test]
fn a_checkout_that_nobody_noted_yet_is_none_of_a_session() {
    let world = World::new("kept-not-noted");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    let mut watching = world.start();
    let _ = watching.checkouts(None).below(&text(&shop));
    world.scan(&mut watching);
    let later = session(ids().unfiled, at(99));
    assert_eq!(given(&watching, &later, &shop), unknown(&shop), "{RULE}");
    watching.since.lock().expect("the times").clear();
    let given = given(&watching, &later, &shop);
    assert!(matches!(given, OfRoutes::By(_)), "{given:?}: {RULE}");
}

/// Work waits for a checkout that is away, and all work while the file of the checkouts cannot be read. A launch and a
/// worker are told which it is and what helps, each by its path.
#[test]
fn a_wait_for_what_the_home_keeps_names_the_way_out_of_it() {
    let world = World::new("kept-way-out");
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    let mut watching = world.start();
    let _ = watching.checkouts(None).below(&text(&far));
    world.scan(&mut watching);
    let place = place(&far);
    let asks = |watching: &Watching| {
        let stands = watching.grounds(None).stands(Some(&place));
        let (ways, way_out) = stands.ways_and_way_out(id(SHOP), Some(at(1)));
        (ways.waits.clone(), way_out)
    };
    assert_eq!(asks(&watching), (None, None), "{RULE}");
    std::fs::remove_file(project_file(&far)).expect("the file goes");
    world.scan(&mut watching);
    let (waits, way_out) = asks(&watching);
    assert!(waits.is_some(), "{RULE}");
    assert_eq!(way_out, None, "its words name the file to bring back");
    world.declare("drive/far", (SHOP, "shop"), None);
    world.scan(&mut watching);
    drop(watching);

    let unread = held(&world.file());
    let (watching, _) = world.start_on_disk();
    let file = world.file().display().to_string();
    let (waits, way_out) = asks(&watching);
    assert_eq!(waits, Some(Why::Forgotten { file: file.clone() }), "{RULE}");
    let way_out = way_out.expect("a way out");
    assert!(way_out.contains(&file), "{way_out}");
    assert!(way_out.contains("the right to read"), "{way_out}");
    drop((unread, watching));

    let drive = world.home.folder().join("drive");
    std::fs::rename(&drive, world.home.folder().join("away")).expect("the drive goes");
    let (watching, _) = world.start_on_disk();
    let (waits, way_out) = asks(&watching);
    assert_eq!(waits.map(OfRoutes::Waits), Some(unknown(&far)), "{RULE}");
    let way_out = way_out.expect("a way out");
    let names = format!("The checkout {} has given", far.display());
    assert!(way_out.starts_with(&names), "{way_out}");
    assert!(way_out.contains("once its drive is back"), "{way_out}");
    assert!(way_out.ends_with(&format!("out of {file}.")), "{way_out}");
}

/// A session is filed under no project, since the file of its checkout did not load, and the checkout goes with its
/// folder. No file that is mended helps it then, so a worker of it is told what does.
#[test]
fn a_wait_in_a_checkout_that_is_gone_names_what_ends_it() {
    let world = World::new("kept-gone-way-out");
    let [shop, clone] = ["shop", "clone"].map(|one| world.declare(one, (SHOP, "shop"), None));
    let mut watching = world.start();
    for one in [&shop, &clone] {
        let _ = watching.checkouts(None).below(&text(one));
    }
    std::fs::write(project_file(&shop), "id = ").expect("the file breaks");
    world.scan(&mut watching);
    let (here, elsewhere) = (place(&shop), place(&clone));
    let began = world.clock.now();
    let asks = |watching: &Watching, place: &Place, project: ProjectId| {
        let stands = watching.grounds(None).stands(Some(place));
        let (ways, way_out) = stands.ways_and_way_out(project, Some(began));
        (ways.waits.clone().map(OfRoutes::Waits), way_out)
    };
    let of_none = |watching: &Watching| asks(watching, &here, ids().unfiled);
    assert_eq!(of_none(&watching), (Some(unknown(&shop)), None), "{RULE}");

    std::fs::remove_dir_all(&shop).expect("the folder goes");
    world.scan(&mut watching);
    let (waits, way_out) = of_none(&watching);
    assert_eq!(waits, Some(unknown(&shop)), "{RULE}");
    let way_out = way_out.expect("a way out");
    let names = format!("The checkout {} is gone with its folder.", shop.display());
    assert!(way_out.starts_with(&names), "{way_out}");
    let new = asks(&watching, &elsewhere, id(SHOP));
    assert!(
        way_out.contains("A new session in another folder"),
        "{way_out}"
    );
    assert_eq!(new, (None, None), "a new session there: {RULE}");

    world.declare("shop", (SHOP, "shop"), None);
    world.scan(&mut watching);
    assert!(
        way_out.contains("also where the folder comes back"),
        "{way_out}"
    );
    assert_eq!(
        of_none(&watching).0,
        Some(unknown(&shop)),
        "it is back: {RULE}"
    );

    std::fs::remove_dir_all(&shop).expect("the folder goes");
    world.scan(&mut watching);
    drop(watching);
    let (watching, _) = world.start_on_disk();
    assert!(
        way_out.contains("after a new start of the daemon"),
        "{way_out}"
    );
    let again = (Some(unknown(&shop)), Some(way_out));
    assert_eq!(of_none(&watching), again, "after a restart: {RULE}");
}

/// Two checkouts disagree about what stands above their project, so the tree has no place for it, and the first session
/// in the second one is filed under none. Its checkout came with it, and is no folder whose file came later: a launch
/// waits there, and so does a worker.
#[test]
fn the_first_session_in_a_checkout_that_disagrees_is_not_placed_by_the_installation_alone() {
    let world = World::new("kept-disagrees");
    let clients = "[default]\ntier = \"fast\"\n";
    world.write("hive-home/projects/clients/router.toml", clients);
    let project = format!("id = \"{}\"\n", id(CLIENTS));
    world.write("hive-home/projects/clients/project.toml", &project);
    let one = world.declare("one", (SHOP, "shop"), Some("clients"));
    let two = world.declare("two", (SHOP, "shop"), None);
    std::fs::create_dir(two.join(".git")).expect("a folder of git");
    let mut watching = world.start();
    let _ = watching.checkouts(None).below(&text(&one));
    world.scan(&mut watching);

    let began = world.clock.now();
    let declared = watching.checkouts(None).below(&text(&two));
    let folder = Spelling::of(Disk.system(), &text(&two));
    let filed = declared.and_then(|declared| declared.declared(ids().node, &folder));
    assert_ne!(filed, Some(id(SHOP)), "the tree has no place for it");
    let first = session(ids().unfiled, began);
    assert_eq!(given(&watching, &first, &two), unknown(&two), "{RULE}");
    let stands = watching.grounds(None).stands(Some(&place(&two)));
    let ways = stands.ways(first.project, Some(began));
    let worker = ways.of(&request(&first), &|_| 0);
    assert_eq!(OfRoutes::from(worker), unknown(&two), "{RULE}");
}

/// A session in a kept checkout whose drive is away calls a worker. The call is told that nobody knows what the
/// file of that checkout says, though another checkout declares the project without a limit.
#[test]
fn a_worker_called_in_a_kept_checkout_that_is_away_is_told_that_its_file_is_not_known() {
    let world = World::new("kept-worker");
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    let near = world.declare("near", (SHOP, "shop"), None);
    std::fs::create_dir(far.join(".git")).expect("a folder of git");
    let mut watching = world.start();
    for checkout in [&far, &near] {
        watching.checkouts(None).below(&text(checkout));
    }
    world.scan(&mut watching);
    let place = place(&far);
    drop(watching);
    let drive = far.parent().expect("the drive");
    std::fs::rename(drive, world.home.folder().join("away")).expect("the drive goes");

    let (watching, _) = world.start_on_disk();
    let stands = watching.grounds(None).stands(Some(&place));
    // The disk can spell none of it now, so it is named as the log has it.
    let recorded = place.checkout.as_ref().expect("a checkout of git");
    let recorded = Root::Repository(PathBuf::from(recorded.as_str()));
    assert_eq!(stands.own, Some(Origin::Root(recorded.clone())), "{RULE}");
    for root in [recorded, Root::Repository(far)] {
        assert!(!stands.snapshot.roots().contains(&root), "{RULE}");
    }
    let limits = |own| limited(&stands.snapshot, id(SHOP), own);
    assert!(limits(None).is_ok(), "the other checkout is known");
    assert!(limits(stands.own.as_ref()).is_err(), "{RULE}");
}

/// A checkout whose drive is away since the start is named by its file, with the project that it declared last, also
/// where another checkout declares that project. Once it is read it is named no more.
#[test]
fn the_file_of_a_checkout_that_is_away_is_named_with_its_project() {
    let world = World::new("kept-unread");
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    let near = world.declare("near", (SHOP, "shop"), None);
    let mut watching = world.start();
    for checkout in [&far, &near] {
        watching.checkouts(None).below(&text(checkout));
    }
    world.scan(&mut watching);
    assert_eq!(watching.grounds(None).unread(), Vec::new(), "{RULE}");
    drop(watching);
    let (drive, away) = (
        far.parent().expect("the drive"),
        world.home.folder().join("away"),
    );
    std::fs::rename(drive, &away).expect("the drive goes");

    let mut watching = world.start_without(1, &far);
    let grounds = watching.grounds(None);
    let file = far.join(".hive").join("project.toml").display().to_string();
    assert_eq!(grounds.unread(), [(id(SHOP), file)], "{RULE}");
    std::fs::rename(&away, drive).expect("the drive is back");
    (world.clock).advance(Span::from_millis(60_000).expect("a minute"));
    let (_, looks) = watching.scan_and_ask();
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    assert_eq!(grounds.unread(), Vec::new(), "{RULE}");
}

/// The project files whose limits are not known for work of the shop in the checkout `at`.
fn unread_for(watching: &Watching, at: &Path) -> Vec<PathBuf> {
    let stands = watching.grounds(None).stands(Some(&place(at)));
    let files = (&*stands.snapshot, Some(&*stands.door));
    let (_, unread) = limits(files, &[id(SHOP)], (stands.own.as_ref(), &stands.mains));
    let problems = unread.into_iter().flatten();
    problems.map(|one| PathBuf::from(one.file)).collect()
}

/// Two clones declare one project, and the file of one is broken before a start. The home still says of which project
/// that one is, so a launch and a worker in the other one learn that its limits are not known. That ends once the file
/// is mended, and once the clone is gone with its folder.
#[test]
fn a_clone_whose_file_never_loaded_is_held_to_the_project_that_it_declared_last() {
    let world = World::new("kept-broken-clone");
    let broken = world.declare("one", (SHOP, "shop"), None);
    let near = world.declare("two", (SHOP, "shop"), None);
    let mut watching = world.start();
    for checkout in [&broken, &near] {
        watching.checkouts(None).below(&text(checkout));
    }
    world.scan(&mut watching);
    let unread = |watching: &Watching| unread_for(watching, &near);
    let file = broken.join(".hive").join("project.toml");
    world.write("one/.hive/project.toml", "id = \n");
    world.scan(&mut watching);
    assert!(unread(&watching).is_empty(), "what it said last holds");
    drop(watching);

    let mut watching = world.start();
    assert_eq!(unread(&watching), std::slice::from_ref(&file), "{RULE}");
    world.scan(&mut watching);
    drop(watching);
    let mut watching = world.start();
    assert_eq!(unread(&watching), [file], "over another start: {RULE}");
    world.declare("one", (SHOP, "shop"), None);
    world.scan(&mut watching);
    assert!(unread(&watching).is_empty(), "{RULE}");

    world.write("one/.hive/project.toml", "id = \n");
    drop(watching);
    std::fs::remove_dir_all(&broken).expect("the clone goes");
    let watching = world.start();
    assert!(unread(&watching).is_empty(), "{RULE}");
}

/// The call of a worker has the registry read a checkout that no session started in since the start. It is one
/// since then, and is awaited no more.
#[test]
fn a_checkout_that_the_call_of_a_worker_brings_is_noted_like_one_of_a_session() {
    let world = World::new("kept-called");
    let new = world.declare("new", (CLIENTS, "clients"), None);
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    world.keep(&[&far]);
    let (drive, away) = (
        far.parent().expect("the drive"),
        world.home.folder().join("away"),
    );
    std::fs::rename(drive, &away).expect("the drive goes");
    let (watching, _) = world.start_on_disk();
    std::fs::rename(&away, drive).expect("the drive is back");
    (world.clock).set(at(5));
    let grounds = watching.grounds(None);
    for (checkout, since) in [(&new, at(5)), (&far, at(0))] {
        grounds.stands(Some(&place(checkout)));
        let known = watching
            .since
            .lock()
            .expect("the times")
            .get(checkout)
            .map(|times| times.since);
        assert_eq!(known, Some(since), "{RULE}");
    }
    assert!(locked(&watching.remembered).is_empty(), "{RULE}");
    assert_eq!(watching.registry().repositories().len(), 2);
}

/// Work in a kept checkout whose drive is away waits, though a second worktree declares the same project. Work of
/// the project in that worktree does not.
#[test]
fn work_waits_for_its_own_checkout_beside_a_second_worktree() {
    let world = World::new("kept-second");
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    let near = world.declare("near", (SHOP, "shop"), None);
    let of_shop = session(id(SHOP), at(1));
    let mut watching = world.start();
    for checkout in [&far, &near] {
        given(&watching, &of_shop, checkout);
    }
    world.scan(&mut watching);
    drop(watching);
    let drive = far.parent().expect("the drive");
    std::fs::rename(drive, world.home.folder().join("away")).expect("the drive goes");
    let watching = world.start_without(1, &far);
    assert_eq!(given(&watching, &of_shop, &far), unknown(&far), "{RULE}");
    let beside = given(&watching, &of_shop, &near);
    assert_eq!(tier(beside), Tier::Standard, "{RULE}");
}

/// A log whose first reads fail, as many as `fails` says.
struct Failing(Box<dyn Reader>, AtomicU64);

impl Reader for Failing {
    fn store(&self) -> StoreId {
        self.0.store()
    }
    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let left = |fails: u64| fails.checked_sub(1);
        if (self.1.try_update(Ordering::SeqCst, Ordering::SeqCst, left)).is_ok() {
            return Err(ReadError::Store(StoreError::new("the test fails the read")));
        }
        self.0.read(scope, after, limit)
    }
    fn get(&self, id: uuid::Uuid) -> Result<Option<Stored>, StoreError> {
        self.0.get(id)
    }
    fn counts(&self) -> Result<Counts, StoreError> {
        self.0.counts()
    }
    fn difference(&self, id: uuid::Uuid) -> Result<Option<Difference>, StoreError> {
        self.0.difference(id)
    }
    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.0.run_named(project, name)
    }
}

/// Neither the file nor the log says the checkouts. It is said once, and work whose project no file declares waits
/// until the log reads.
#[test]
fn a_log_that_does_not_read_either_is_said_once_and_work_waits_for_it() {
    let mut world = World::new("kept-neither");
    let shop = world.declare("shop", (SHOP, "shop"), None);
    world.recorded(1, &shop);
    std::fs::create_dir_all(world.hive()).expect("the home");
    std::fs::write(world.file(), "{").expect("the file");
    let reader = Failing(Box::new(world.store.reader()), AtomicU64::new(2));
    let (files, places) = (Arc::new(FilesOnDisk), Arc::new(Disk));
    let (mut watching, lines) = world.start_with(files, places, Box::new(reader));
    lines.taken();
    let nowhere = world.home.folder().to_owned();
    let of_nobody = session(id(CLIENTS), at(1));
    for says in [1, 0] {
        assert_eq!(world.scan(&mut watching), None);
        let said = lines.taken();
        assert_eq!(
            said.matches("does not say the checkouts either").count(),
            says,
            "{said}"
        );
        let waits = given(&watching, &of_nobody, &nowhere);
        assert!(matches!(waits, OfRoutes::Waits(_)), "{RULE}: {waits:?}");
    }
    let said = world.scan(&mut watching).expect("work is asked for again");
    assert!(said.contains("the log says the checkouts now"), "{said}");
    let given = given(&watching, &of_nobody, &nowhere);
    assert_eq!(tier(given), Tier::Standard, "{RULE}");
    assert_eq!(world.kept(), [shop], "{RULE}");
}

/// A checkout that gave no answer before the clock was set back is asked for again at the next scan.
#[test]
fn a_clock_that_was_set_back_keeps_no_checkout_away() {
    let world = World::new("kept-clock");
    let far = world.declare("drive/far", (SHOP, "shop"), None);
    world.keep(&[&far]);
    let drive = far.parent().expect("the drive").to_owned();
    let away = world.home.folder().join("away");
    std::fs::rename(&drive, &away).expect("the drive goes");
    (world.clock).set(at(10_000));
    let (mut watching, _) = world.start_on_disk();
    std::fs::rename(&away, &drive).expect("the drive is back");
    (world.clock).set(at(10_000 - 1_440));
    let (_, looks) = watching.scan_and_ask();
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    assert_eq!(watching.registry().repositories(), [far], "{RULE}");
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
        let (watching, _) = world.start_by(Arc::clone(&places) as Arc<dyn Resolve>);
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

/// A launch names a folder of the log by its id, and the daemon asks the disk for that folder then. One that the
/// transcript of somebody else puts on another machine is asked for no more than at the start.
#[test]
fn a_launch_asks_for_no_folder_of_the_log_on_another_machine() {
    let mut world = World::new("kept-led-share");
    let [near, share, was] =
        [r"C:\work\shop", r"\\server\share\shop", r"C:\work\farm"].map(Path::new);
    for (number, folder) in [(1, near), (2, share)] {
        world.recorded_on(ids().node, number, (folder, Some(was)));
    }
    let places = Arc::new(Noted(Mutex::default()));
    let on = Arc::clone(&places) as Arc<dyn Resolve>;
    let (watching, _) = world.start_on(Arc::new(FilesOnDisk), on);
    let grounds = watching.grounds(None);
    let log = world.store.reader();
    for (folder, is_asked) in [(near, true), (share, false)] {
        places.0.lock().expect("the questions").clear();
        let named = text(folder).workspace(ids().node);
        let leads = grounds.spelled((id(SHOP), ids().node), named, Some(&log));
        assert_eq!(leads, None, "nothing stands on this double: {RULE}");
        let asked = places.0.lock().expect("the questions");
        assert_eq!(!asked.is_empty(), is_asked, "{RULE}: {folder:?}: {asked:?}");
    }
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
    let (mut watching, lines) = world.start_by(Arc::new(places));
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

/// Folders of the log that never answer hold up no scan: a change of a file of the person is taken, and the file
/// of the home is written once each folder was asked for.
#[test]
fn folders_of_the_log_that_do_not_answer_hold_up_no_scan() {
    let mut world = World::new("kept-log-slow");
    let dead = |number: usize| {
        let folder = world.home.folder().join(format!("a-dead-{number}"));
        std::fs::create_dir_all(&folder).expect("a folder");
        FilesOnDisk.canonical(&folder).expect("a folder")
    };
    let dead: Vec<PathBuf> = (0..SIDE_BY_SIDE).map(dead).collect();
    let quick = world.declare("quick", (SHOP, "shop"), None);
    for (number, folder) in (1..).zip(dead.iter().chain([&quick])) {
        world.recorded(number, folder);
    }
    let (answers, waits): (Sender<()>, _) = channel();
    let places = Slow {
        checkouts: dead.iter().map(|one| text(one)).collect(),
        answers: Mutex::new(waits),
    };
    let (mut watching, lines) = world.start_on(Arc::new(FilesOnDisk), Arc::new(places));
    world.write("hive-home/router.toml", "[default]\ntier = \"max\"\n");
    // The scan asks for as many more, which its next one finds.
    let (_, looks) = {
        (world.clock).advance(Span::from_millis(SCAN_EVERY_MS).expect("an interval"));
        watching.scan_and_ask()
    };
    let said = lines.taken();
    let named = format!("{SIDE_BY_SIDE} folders of the log did not answer yet");
    assert!(
        said.contains(&named) && said.contains("still to be asked: 1"),
        "{said}"
    );
    assert!(
        !world.file().exists(),
        "one folder was not asked for: {RULE}"
    );
    let nowhere = world.home.folder().to_owned();
    let unfiled = session(ids().unfiled, at(1));
    assert_eq!(
        tier(given(&watching, &unfiled, &nowhere)),
        Tier::Max,
        "{RULE}"
    );
    assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
    world.scan(&mut watching);
    assert_eq!(world.kept(), [quick], "{RULE}");
    drop(answers);
}

/// Of two kept checkouts, one within the other, that gave no answer, a session is given the nearest one.
#[test]
fn a_session_is_given_the_nearest_kept_checkout_above_it() {
    let world = World::new("kept-nested");
    let outer = world.declare("outer", (CLIENTS, "clients"), None);
    let inner = world.declare("outer/a/inner", (SHOP, "shop"), None);
    world.keep(&[&outer, &inner]);
    for checkout in [&outer, &inner] {
        std::fs::remove_file(checkout.join(".hive").join("project.toml")).expect("the file goes");
    }
    // No way leads to the inner one past the outer one.
    let silent = Arc::new(alike::Silent::of(&outer));
    let (watching, _) = world.start_by(Arc::clone(&silent) as Arc<dyn Resolve>);
    silent.answers();
    let below = inner.join("src");
    std::fs::create_dir_all(&below).expect("a folder");
    watching.checkouts(None).below(&text(&below));
    assert_eq!(watching.registry().repositories(), [inner], "{RULE}");
}

/// A clock on which each question is a millisecond later than the one before.
struct Ticking(AtomicU64);

impl Clock for Ticking {
    fn now(&self) -> Timestamp {
        let asked = self.0.fetch_add(1, Ordering::SeqCst);
        let after = Span::from_millis(asked).expect("a time");
        at(0).checked_add(after).expect("a time")
    }
}

/// Those that were read are added together, with one snapshot: they are checkouts since one moment.
#[test]
fn the_checkouts_that_were_read_are_added_together() {
    let world = World::new("kept-together");
    let checkouts = ["one", "two", "three"].map(|name| world.declare(name, (SHOP, "shop"), None));
    let (mut watching, _) = world.start_on_disk();
    watching.clock = Arc::new(Ticking(AtomicU64::new(0)));
    let looking = watching.looking().expect("a folder of the home");
    for checkout in &checkouts {
        let read = Registry::read_repository(&watching.registry, checkout, &FilesOnDisk);
        let ReadCheckout::New(read) = read else {
            panic!("{} is no root yet", checkout.display());
        };
        looking.those_read().push(ToAdd {
            checkout: checkout.clone(),
            read: *read,
            leads: None,
        });
    }
    looking.add_those_read();
    assert_eq!(watching.registry().repositories(), checkouts);
    let since = watching.since.lock().expect("the times");
    let since: BTreeSet<Timestamp> = since.values().map(|times| times.since).collect();
    assert_eq!(since.len(), 1, "{RULE}: {since:?}");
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

/// The disk, and how often a folder is asked for on it.
struct Resolved(AtomicU64);

impl Resolve for Resolved {
    fn system(&self) -> System {
        Disk.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.0.fetch_add(1, Ordering::SeqCst);
        Disk.resolve(folder)
    }

    fn stands(&self, path: &str) -> Stands {
        self.0.fetch_add(1, Ordering::SeqCst);
        Disk.stands(path)
    }
}

/// The hook of a call of a worker waits while its files are read. What that asks of the disk grows neither with the
/// folders that the home lists nor with the checkouts that the start read, also in a repository below a checkout, and
/// from the first call after a start or a scan on: both ask for the folders on their own thread.
#[test]
fn a_call_of_a_worker_asks_for_no_other_checkout_and_no_folder_that_the_home_lists() {
    let asked = |count: usize| {
        let world = World::new("kept-listed");
        let plain = world.declare("plain", (CLIENTS, "clients"), None);
        let desk = plain.join("desk");
        std::fs::create_dir_all(desk.join(".git")).expect("a repository");
        let mut listed = format!("id = \"{}\"\n", id(SHOP));
        let mut kept = vec![plain];
        for number in 0..count {
            let folder = world.home.folder().join(format!("beside-{number}"));
            listed += &format!("\n[[workspace]]\npath = '{}'\n", folder.display());
            let many = format!("many-{number}");
            let file =
                format!("id = \"019af463-8f9b-7009-8203-{number:012}\"\nname = \"{many}\"\n");
            world.write(&format!("{many}/.hive/project.toml"), &file);
            let many = world.home.folder().join(many);
            kept.push(FilesOnDisk.canonical(&many).expect("a folder"));
        }
        let of_the_home = "hive-home/projects/shop/project.toml";
        world.write(of_the_home, &listed);
        world.keep(&kept.iter().map(PathBuf::as_path).collect::<Vec<_>>());
        let files = Arc::new(Counted(AtomicU64::new(0)));
        let places = Arc::new(Resolved(AtomicU64::new(0)));
        let (mut watching, _) = world.start_on(
            Arc::clone(&files) as Arc<dyn Files>,
            Arc::clone(&places) as Arc<dyn Resolve>,
        );
        looked(&watching);
        watching.defined();
        assert_eq!(watching.registry().repositories().len(), count + 1);
        let made = |watching: &Watching| {
            let (snapshot, made) = (watching.current(), watching.policied.lock());
            let made = made.expect("the policies");
            made.as_ref()
                .is_some_and(|made| Arc::ptr_eq(&made.snapshot, &snapshot))
        };
        assert!(made(&watching), "the start makes the policies: {RULE}");
        let (grounds, place) = (watching.grounds(None), place(&desk));
        let asked = || [&files.0, &places.0].map(|asked| asked.load(Ordering::SeqCst));
        let call = || {
            let before = asked();
            let ways = grounds.stands(Some(&place)).ways(id(SHOP), Some(at(1)));
            assert_eq!(ways.waits, None, "{RULE}");
            let after = asked();
            [after[0] - before[0], after[1] - before[1]]
        };
        let of_the_start = [call(), call()];
        world.write(of_the_home, &format!("{listed}\n"));
        world.scan(&mut watching);
        assert!(made(&watching), "the scan makes the policies: {RULE}");
        [of_the_start, [call(), call()]]
    };
    assert_eq!(asked(2), asked(40), "{RULE}");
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
