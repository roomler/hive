//! The spellings of one place are one place.
//!
//! `fixtures/places/spellings.json` holds the spellings of one workspace on the three systems,
//! twenty and more, each with what the file system of its system said of it: the spelling as the
//! harness reported it under a root `<root>`, the system, the kind of spelling, whether its system
//! makes it in a test and with what, and the resolution recorded there, under the same root. The
//! replay test reads the records through the tree on every system. The test of the file system
//! makes, on the system that it runs on, each spelling of that system that a test can make, under
//! a temporary home of the kit, and holds what the resolver says to what the fixture recorded.
//!
//! A bind mount is made in a mount namespace of its own (`unshare`), which the test itself cannot
//! enter, so this test executable resolves the folder there, started by the test as a helper
//! ([`helper_resolves_a_folder_in_a_namespace_of_its_own`]). Every program that a test starts, it
//! starts through the process layer of the kit, and none is left at its end.
//!
//! The tree reads each log in several orders of arrival, and is one tree in every order. A test
//! that holds a store is a function of the store that it is given, `case`, which its `#[test]`
//! calls once for each store: the store in memory, and the store of block B08 once it joins.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use hive_core::actor::Actor;
use hive_core::clock::Draw;
use hive_core::event::placement::{Chosen, Level};
use hive_core::event::workspace::Recorded;
use hive_core::event::{Data, Event, EventFields, EventId, Source, agent, placement, run, session};
use hive_core::id::{
    AgentId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::place::links::Stands;
use hive_core::place::{Folder, Spelling, System};
use hive_core::placement::{DialSetting, Reason, Tier, TierSource};
use hive_core::spine::{Hosting, Shape, Trigger};
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Store, StoreId, catch_up, rebuild};
use hive_store::ingest::places::disk::canonical;
use hive_store::ingest::places::{Disk, Resolution, Resolve};
use hive_store::projections::tree::Tree;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::{Ended, Group};
use serde_json::Value;

/// The fixture of the spellings.
const SPELLINGS: &str = include_str!("../fixtures/places/spellings.json");

/// Where a failure of a resolution is mended.
const RESOLVER: &str = "Disk::resolve in crates/hive-store/src/ingest/places/disk.rs";

/// Where a failure of a place is mended.
const PLACES: &str = "Places::place in crates/hive-store/src/projections/tree/places.rs";

/// Where a failure of the tree that follows a log is mended.
const TREE: &str = "the tree in crates/hive-store/src/projections/tree/mod.rs";

/// The three systems.
const SYSTEMS: [System; 3] = [System::Windows, System::MacOs, System::Linux];

/// How long a test gives a program that it starts to end by itself: far past what a system takes
/// to start one, a distribution of WSL among them, and bounded, so that a test fails and never
/// hangs.
const WAIT: Duration = Duration::from_secs(120);

/// The variable that names the folder that the helper resolves.
const RESOLVE: &str = "HIVE_PLACES_RESOLVE";

/// The name of the helper, as the runner of the tests filters it.
const HELPER: &str = "helper_resolves_a_folder_in_a_namespace_of_its_own";

/// A time of the tests: a second after their start.
fn time(second: usize) -> Timestamp {
    let second = i64::try_from(second).expect("a second of the tests");
    Timestamp::from_unix_millis(1_893_484_800_000 + second * 1000).expect("a time")
}

/// The node of the tests.
fn node() -> NodeId {
    Draw::given(time(0), [3; RANDOM_BYTES]).id(NodeId::new)
}

/// A folder of a text that is one.
fn folder(text: &str) -> Folder {
    Folder::new(text).unwrap_or_else(|why| panic!("{text:?} is a folder: {why}"))
}

/// A folder of the file system, as text.
fn text_of(path: &Path) -> &str {
    path.to_str()
        .expect("the folders of the tests are Unicode text")
}

/// One spelling of the fixture, its texts with their placeholders.
struct Spelt {
    system: System,
    kind: String,
    folder: String,
    made: String,
    resolved: String,
    source: Option<String>,
}

/// The fixture: the place of each system, and the spellings.
struct Fixture {
    places: BTreeMap<System, String>,
    spellings: Vec<Spelt>,
}

impl Fixture {
    fn read() -> Self {
        let fixture: Value = serde_json::from_str(SPELLINGS).expect("the fixture is JSON");
        assert_eq!(fixture["format"], 1, "the fixture is of format 1");
        let system = |name: &str| -> System {
            serde_json::from_value(Value::String(name.to_owned()))
                .unwrap_or_else(|why| panic!("{name} is a system: {why}"))
        };
        let places = fixture["places"]
            .as_object()
            .expect("the fixture names the place of each system")
            .iter()
            .map(|(name, place)| {
                let place = place.as_str().expect("a place is a folder");
                (system(name), place.to_owned())
            })
            .collect();
        let spellings = fixture["spellings"]
            .as_array()
            .expect("the fixture holds the spellings")
            .iter()
            .map(|spelt| {
                let text = |name: &str| {
                    spelt[name]
                        .as_str()
                        .unwrap_or_else(|| panic!("a spelling states its {name}: {spelt}"))
                        .to_owned()
                };
                Spelt {
                    system: system(&text("system")),
                    kind: text("kind"),
                    folder: text("folder"),
                    made: text("made"),
                    resolved: text("resolved"),
                    source: spelt["source"].as_str().map(str::to_owned),
                }
            })
            .collect();
        Self { places, spellings }
    }

    /// The spellings of a system, in the order of the fixture.
    fn of(&self, system: System) -> impl Iterator<Item = &Spelt> {
        self.spellings
            .iter()
            .filter(move |spelt| spelt.system == system)
    }
}

/// What the placeholders of the fixture stand for on one runner, or in the replay.
#[derive(Clone, Default, Debug)]
struct Values {
    /// `<root>`, and in upper case `<ROOT>`.
    root: String,
    /// `<drive>`, and in lower case `<d>`.
    drive: String,
    /// `<rest>`, in upper case `<REST>`, and with slashes `<rest/>`.
    rest: String,
    /// `<distro>`.
    distro: String,
    /// `<device>`.
    device: String,
    /// `<in-fs>`.
    in_fs: String,
}

impl Values {
    /// Invented values of a system, for the replay.
    fn invented(system: System) -> Self {
        let home = "hive-places-4242-0";
        match system {
            System::Windows => Self {
                root: format!(r"D:\Users\dev\AppData\Local\Temp\{home}"),
                drive: "D".to_owned(),
                rest: format!(r"\Users\dev\AppData\Local\Temp\{home}"),
                distro: "Cedar".to_owned(),
                ..Self::default()
            },
            System::MacOs => Self {
                root: format!("/var/folders/zz/dev/T/{home}"),
                ..Self::default()
            },
            System::Linux => Self {
                root: format!("/tmp/{home}"),
                device: "259:3".to_owned(),
                in_fs: format!("/{home}"),
                ..Self::default()
            },
        }
    }

    /// A text of the fixture with its placeholders filled.
    fn fill(&self, text: &str) -> String {
        text.replace("<root>", &self.root)
            .replace("<ROOT>", &self.root.to_uppercase())
            .replace("<drive>", &self.drive)
            .replace("<d>", &self.drive.to_lowercase())
            .replace("<rest>", &self.rest)
            .replace("<REST>", &self.rest.to_uppercase())
            .replace("<rest/>", &self.rest.replace('\\', "/"))
            .replace("<distro>", &self.distro)
            .replace("<device>", &self.device)
            .replace("<in-fs>", &self.in_fs)
    }
}

/// The record of a folder on a node, as the ingest writes it: with what the file system said.
fn record(system: System, node: NodeId, reported: &Folder, said: Resolution) -> Recorded {
    Recorded {
        workspace: reported.workspace(node),
        system,
        folder: reported.clone(),
        resolved: said.resolved,
        source: said.source.map(|source| folder(&source)),
        checkout: said.checkout,
        repository: said.repository,
    }
}

/// A new store in memory.
fn memory() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
}

/// The random bytes of a made id: a kind of id, then a number.
fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

/// The run, the agent and the session of a session of a log.
#[derive(Clone, Copy)]
struct Ids {
    run: RunId,
    agent: AgentId,
    session: SessionId,
}

/// The texts of a log of one node, as `hive-core` writes its events, each from Hive.
struct Log {
    node: NodeId,
    texts: Vec<String>,
}

impl Log {
    fn new(node: NodeId) -> Self {
        Self {
            node,
            texts: Vec::new(),
        }
    }

    /// An event at a second of the tests, with an id made from its place in the log.
    fn push(
        &mut self,
        second: usize,
        (run, agent, session): (Option<RunId>, Option<AgentId>, Option<SessionId>),
        actor: Option<Actor>,
        data: Data,
    ) {
        let number = u8::try_from(self.texts.len()).expect("fewer than 256 events");
        let at = time(second);
        let event = Event::new(EventFields {
            id: EventId::new(at, random(0x51, number)),
            at,
            node: self.node,
            source: Source::Hive,
            run,
            agent,
            session,
            turn: None,
            actor,
            data,
        })
        .expect("an event of the tests keeps the rules of its kind");
        self.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
    }

    /// The record of a workspace, at a second.
    fn record(&mut self, second: usize, recorded: &Recorded) {
        self.push(second, (None, None, None), None, recorded.clone().into());
    }

    /// A session that Hive started in a workspace at a second, at the word of a person, in a run
    /// and under a root agent of its own: the ids of each are made from the number.
    fn session(&mut self, second: usize, number: u8, workspace: WorkspaceId) -> Ids {
        let ids = Ids {
            run: RunId::new(time(0), random(0x52, number)),
            agent: AgentId::new(time(0), random(0x53, number)),
            session: SessionId::new(time(0), random(0x54, number)),
        };
        let person = PersonId::new(time(0), random(0x55, 1));
        let started = run::Started {
            project: ProjectId::new(time(0), random(0x56, 1)),
            name: format!("run-{number}").parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: person,
        };
        let by = Some(Actor::Person { person });
        self.push(second, (Some(ids.run), None, None), by, started.into());
        let root = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "root".parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let tree = (Some(ids.run), Some(ids.agent), None);
        self.push(second, tree, None, root.into());
        let start = session::Started {
            harness: "claude-code".parse().expect("a name"),
            workspace,
            harness_id: None,
        };
        let tree = (Some(ids.run), Some(ids.agent), Some(ids.session));
        self.push(second, tree, None, start.into());
        ids
    }

    /// A placement that Hive chose for a session by a rule and enforced at a second, in a
    /// workspace.
    fn enforced(&mut self, second: usize, ids: Ids, workspace: WorkspaceId) {
        let chosen = Chosen {
            harness: "claude-code".parse().expect("a name"),
            node: self.node,
            workspace,
            tier: Tier::Deep,
            model: DialSetting::from_reported("claude-opus-4-5").expect("a model"),
            effort: None,
            account: None,
            reason: Reason {
                harness: None,
                tier: TierSource::Rule {
                    rule: "reviewers".parse().expect("a name"),
                    project: None,
                },
                downgraded_from: None,
                account: None,
                node: None,
                workspace: None,
            },
        };
        let decided = placement::Decided::by_the_router(chosen, Level::Enforce);
        let tree = (Some(ids.run), Some(ids.agent), Some(ids.session));
        self.push(second, tree, None, decided.into());
    }
}

/// The tree that follows a store given the texts of a log, in several orders of arrival: all in
/// one batch, one by one from the last, the even places after the odd, and all of them twice. A
/// tree rebuilt from each store is the tree that followed it, and the trees of every order are one.
fn follow<S: Store>(make: &impl Fn() -> S, texts: &[String]) -> Tree {
    let one =
        |place: usize| -> Vec<String> { texts.iter().skip(place).step_by(2).cloned().collect() };
    let orders: Vec<Vec<Vec<String>>> = vec![
        vec![texts.to_vec()],
        texts.iter().rev().map(|text| vec![text.clone()]).collect(),
        vec![one(1), one(0)],
        vec![texts.to_vec(), texts.to_vec()],
    ];
    let mut trees = orders.into_iter().map(|batches| {
        let mut store = make();
        let mut tree = Tree::default();
        let mut reached = None;
        for batch in batches {
            store.append(batch).expect("the store appends");
            reached =
                catch_up(&mut tree, &store.reader(), reached.as_ref()).expect("the store reads");
        }
        let mut rebuilt = Tree::default();
        rebuild(&mut rebuilt, &store.reader()).expect("the store reads");
        assert!(
            rebuilt == tree,
            "a rebuilt tree is the tree that followed: {TREE}"
        );
        tree
    });
    let first = trees.next().expect("a tree");
    for tree in trees {
        assert!(
            tree == first,
            "the tree does not depend on the order of arrival: {TREE}"
        );
    }
    first
}

/// The tree of a log that holds these records of a node, each at the second of its number.
fn tree_of<S: Store>(make: &impl Fn() -> S, node: NodeId, records: &[(usize, &Recorded)]) -> Tree {
    let mut log = Log::new(node);
    for (second, recorded) in records {
        log.record(*second, recorded);
    }
    follow(make, &log.texts)
}

/// The checklist's third line, as a replay on every system: the records of the twenty spellings,
/// read by the tree in every order of arrival, give one place, shown as the folder that they
/// resolve to and, since no session started in it, by its least workspace.
#[test]
fn twenty_spellings_of_one_workspace_are_one_place() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let fixture = Fixture::read();
        assert!(
            fixture.spellings.len() >= 20,
            "the fixture holds twenty spellings and more"
        );
        let node = node();
        for system in SYSTEMS {
            let values = Values::invented(system);
            let records: Vec<Recorded> = fixture
                .of(system)
                .map(|spelt| {
                    let said = Resolution {
                        resolved: Some(folder(&values.fill(&spelt.resolved))),
                        source: spelt.source.as_ref().map(|source| values.fill(source)),
                        checkout: None,
                        repository: None,
                    };
                    record(system, node, &folder(&values.fill(&spelt.folder)), said)
                })
                .collect();
            let workspaces: BTreeSet<WorkspaceId> =
                records.iter().map(|recorded| recorded.workspace).collect();
            assert_eq!(
                workspaces.len(),
                records.len(),
                "each spelling of {system:?} is a workspace of its own"
            );
            let place = Spelling::of(system, &folder(&values.fill(&fixture.places[&system])));
            let numbered: Vec<(usize, &Recorded)> = records.iter().enumerate().collect();
            let tree = tree_of(&make, node, &numbered);
            let shown = tree
                .place(records[0].workspace)
                .expect("the tree places a recorded workspace");
            assert_eq!(
                (shown.key.as_str(), shown.folder.as_str()),
                (place.key(), place.text()),
                "{system:?}: the place is shown by the folder of its records, resolved: {PLACES}"
            );
            assert_eq!(
                Some(&shown.workspace),
                workspaces.first(),
                "{system:?}: a place that no session started in is shown by its least workspace: {PLACES}"
            );
            for (spelt, recorded) in fixture.of(system).zip(&records) {
                assert_eq!(
                    tree.place(recorded.workspace).as_ref(),
                    Some(&shown),
                    "{system:?}: {} ({}) is in the one place: {PLACES}",
                    spelt.kind,
                    spelt.folder
                );
            }
        }
    }
    case(memory);
}

/// What the test of the file system made under its home, and why it could not make the rest.
struct Made {
    /// What the placeholders stand for on this runner.
    values: Values,
    /// Why a spelling that needs this could not be made, by what the fixture says that it needs.
    lacks: BTreeMap<&'static str, String>,
}

impl Made {
    /// Why a spelling cannot be made here, where it cannot.
    fn lacks(&self, spelt: &Spelt) -> Option<&str> {
        let cased = spelt.folder.contains("<ROOT>") || spelt.folder.contains("<REST>");
        cased
            .then(|| self.lacks.get("another case"))
            .flatten()
            .or_else(|| self.lacks.get(spelt.made.as_str()))
            .map(String::as_str)
    }
}

/// Makes the home of the test of the file system: the folder `src/shopfront` with a file in it,
/// `src/next`, the links, the junction and the folder of the bind mount that the fixture names,
/// and reads what this runner has of the rest. `Err` where the home itself is not as the fixture
/// asks, and the system's spellings are all passed over.
fn make_home(home: &Path, group: &mut Group) -> Result<Made, String> {
    let src = home.join("src");
    let shopfront = src.join("shopfront");
    std::fs::create_dir_all(&shopfront).expect("the folder is made");
    std::fs::write(shopfront.join("notes.txt"), "Notes of an invented shop.\n")
        .expect("the file is written");
    std::fs::create_dir(src.join("next")).expect("the folder is made");
    let resolved = canonical(home).ok_or("the home does not resolve")?;
    let resolved = resolved.to_str().ok_or("the home is not Unicode text")?;
    let mut values = Values::default();
    let mut lacks = BTreeMap::new();
    match System::here() {
        System::Windows => {
            let (drive, rest) = resolved
                .split_once(':')
                .filter(|(drive, rest)| drive.len() == 1 && rest.starts_with('\\'))
                .ok_or("the home is on no drive")?;
            values.root = resolved.to_owned();
            values.drive = drive.to_uppercase();
            values.rest = rest.to_owned();
        }
        System::MacOs => {
            values.root = resolved
                .strip_prefix("/private")
                .filter(|root| root.starts_with('/'))
                .ok_or("the home is not under /private")?
                .to_owned();
        }
        System::Linux => {
            values.root = resolved.to_owned();
            let source = Disk
                .resolve(&folder(resolved))
                .source
                .ok_or("the mount table names no source of the home")?;
            let (device, in_fs) = source
                .split_once(' ')
                .ok_or("a source is a device and a folder")?;
            values.device = device.to_owned();
            values.in_fs = in_fs.to_owned();
        }
    }
    if !Path::new(&resolved.to_uppercase()).is_dir() {
        lacks.insert(
            "another case",
            "the file system of the home has case".to_owned(),
        );
    }

    std::fs::create_dir(home.join("links")).expect("the folder is made");
    std::fs::create_dir(home.join("relative")).expect("the folder is made");
    std::fs::create_dir(home.join("bound")).expect("the folder is made");
    let links = [
        (home.join("links").join("shopfront"), shopfront.clone()),
        (home.join("up"), src.clone()),
        (
            home.join("relative").join("shopfront"),
            Path::new("..").join("src").join("shopfront"),
        ),
    ];
    for (at, to) in links {
        if let Err(why) = link(&to, &at) {
            lacks.insert(
                "link",
                format!("a symbolic link needs a right that this session has not: {why}"),
            );
        }
    }
    if cfg!(windows) {
        let joined = home.join("joined");
        let line = format!(r#"mklink /J "{}" "{}""#, text_of(&joined), text_of(&src));
        match run(group, "mklink", cmd(&line)) {
            Ok((Ended::Exit(0), _)) if joined.join("shopfront").is_dir() => {}
            Ok((ended, _)) => {
                lacks.insert("junction", format!("mklink /J made no junction: {ended:?}"));
            }
            Err(why) => {
                lacks.insert("junction", why);
            }
        }
        let line = format!(r#"for %I in ("{}") do @echo %~sI"#, text_of(&shopfront));
        let short = run(group, "short name", cmd(&line)).map(|(_, output)| {
            let output = String::from_utf8_lossy(&output).trim().to_owned();
            output.rsplit('\\').next().unwrap_or_default().to_owned()
        });
        match short {
            Ok(short) if short == "SHOPFR~1" => {}
            Ok(short) if short.eq_ignore_ascii_case("shopfront") || short.is_empty() => {
                lacks.insert(
                    "short name",
                    "the volume of the home makes no short names of eight and three letters"
                        .to_owned(),
                );
            }
            Ok(short) => {
                lacks.insert(
                    "short name",
                    format!("the volume named the folder {short}, and not SHOPFR~1"),
                );
            }
            Err(why) => {
                lacks.insert("short name", why);
            }
        }
        match distribution(group) {
            Ok(distro) => {
                let letter = values.drive.to_lowercase();
                let through = format!(r"\\wsl.localhost\{distro}\mnt\{letter}");
                match std::fs::metadata(&through) {
                    Ok(meta) if meta.is_dir() => values.distro = distro,
                    Ok(_) => {
                        lacks.insert(
                            "wsl",
                            format!("the distribution of WSL mounts no drive at /mnt/{letter}"),
                        );
                    }
                    Err(why) => {
                        lacks.insert(
                            "wsl",
                            format!("the distribution of WSL does not show its /mnt/{letter} to Windows: {why}"),
                        );
                    }
                }
            }
            Err(why) => {
                lacks.insert("wsl", why);
            }
        }
    }
    Ok(Made { values, lacks })
}

/// A symbolic link to a folder.
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(to, at)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(to, at)
    }
}

/// A command line of `cmd`, passed to it as it is written, with no AutoRun of the user.
#[cfg(windows)]
fn cmd(line: &str) -> Command {
    use std::os::windows::process::CommandExt;

    let mut command = Command::new("cmd");
    command.raw_arg("/d /c").raw_arg(line);
    command
}

/// `cmd` is a program of Windows alone.
#[cfg(not(windows))]
fn cmd(line: &str) -> Command {
    let _ = line;
    unreachable!("cmd is started on Windows alone")
}

/// Starts a program in the group, waits for its end, and gives how it ended with its standard
/// output: `Err` with why where it does not start or does not end within its wait.
fn run(group: &mut Group, name: &str, command: Command) -> Result<(Ended, Vec<u8>), String> {
    let place = group
        .start_with(name, command, Stdio::piped(), Stdio::null())
        .map_err(|why| format!("{name} does not start: {why}"))?;
    let ended = group
        .end(place, WAIT)
        .map_err(|why| format!("{name} does not end: {why}"))?;
    let mut output = Vec::new();
    if let Some(mut out) = group.at(place).and_then(|proc| proc.take_output()) {
        out.read_to_end(&mut output)
            .map_err(|why| format!("the output of {name} does not read: {why}"))?;
    }
    Ok((ended, output))
}

/// The distribution of WSL that `wsl.exe` marks as its default, as `wsl.exe -l -v` lists it in
/// UTF-16: `Err` with why where none is installed.
fn distribution(group: &mut Group) -> Result<String, String> {
    let mut command = Command::new("wsl.exe");
    command.args(["-l", "-v"]);
    let (ended, output) = run(group, "wsl", command)?;
    if ended != Ended::Exit(0) {
        return Err(format!(
            "no distribution of WSL is installed: wsl.exe -l -v {ended:?}"
        ));
    }
    let units: Vec<u16> = output
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let listed = String::from_utf16_lossy(&units);
    listed
        .lines()
        .find_map(|line| line.trim_start_matches('\u{feff}').trim().strip_prefix('*'))
        .and_then(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .ok_or_else(|| "no distribution of WSL is marked as the default".to_owned())
}

/// Resolves a folder below the bind mount of `src` at `bound` of the home, in a mount namespace of
/// its own that `unshare` makes, where this test executable runs the helper: `Err` with why where
/// the system refuses the namespace or the mount.
fn resolve_bound(home: &Path, bound: &Folder, group: &mut Group) -> Result<Resolution, String> {
    let exe = std::env::current_exe().expect("the path of the test executable");
    let mut command = Command::new("unshare");
    command
        .args([
            "--user",
            "--map-root-user",
            "--mount",
            "sh",
            "-c",
            r#"mount --bind "$1" "$2" && echo mounted && exec "$3" "$4" --exact --ignored --nocapture"#,
            "sh",
        ])
        .arg(home.join("src"))
        .arg(home.join("bound"))
        .arg(exe)
        .arg(HELPER)
        .env(RESOLVE, bound.as_str());
    let (ended, output) = run(group, "unshare", command)?;
    let output = String::from_utf8_lossy(&output);
    if !output.lines().any(|line| line == "mounted") {
        return Err(format!(
            "the system refused the namespace or the bind mount: unshare {ended:?}"
        ));
    }
    assert_eq!(
        ended,
        Ended::Exit(0),
        "the helper resolves the folder in its namespace: {output}"
    );
    let said = |name: &str| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
            .map(str::to_owned)
    };
    Ok(Resolution {
        resolved: said("resolved").map(|text| folder(&text)),
        source: said("source"),
        checkout: None,
        repository: None,
    })
}

/// A helper program: this test executable, which the test of the file system starts inside a
/// mount namespace of its own, where it resolves the folder that [`RESOLVE`] names with `Disk`
/// and says on its standard output what the resolver said, a line `resolved <folder>` and a line
/// `source <source>` where it says them. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the test of the file system starts in a mount namespace of its own; it does nothing without its variable"]
fn helper_resolves_a_folder_in_a_namespace_of_its_own() {
    let Ok(asked) = std::env::var(RESOLVE) else {
        return;
    };
    let said = Disk.resolve(&folder(&asked));
    if let Some(resolved) = said.resolved {
        println!("resolved {}", resolved.as_str());
    }
    if let Some(source) = said.source {
        println!("source {source}");
    }
}

/// The checklist's third line, on the file system: each spelling of the fixture that this system
/// can make resolves to a folder whose key is the key of the place that the fixture records, on
/// that system. A spelling that needs what the machine has not, a distribution of WSL, the right
/// to mount or names of eight and three letters on its volume, is passed over with a line on the
/// standard error that names it and why, and the fixture says what each needs (`made`). The
/// place is one, shown by its least workspace and known by the key of that record: the key of the
/// fixture, and on Linux the key of the bind mount where the workspace of the bind mount is the
/// least, which its source joins to the place.
#[test]
fn the_spellings_that_this_system_can_make_resolve_to_the_key_of_the_place() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let fixture = Fixture::read();
        let system = System::here();
        let node = node();
        let home = Home::new("places").expect("a home of the test");
        let mut group = Group::new();
        let made = match make_home(home.folder(), &mut group) {
            Ok(made) => made,
            Err(why) => {
                eprintln!("passed over: every spelling of {system:?}: {why}");
                assert!(group.left().is_empty(), "{:?}", group.left());
                return;
            }
        };
        let values = &made.values;
        let mut records = Vec::new();
        let mut views = BTreeSet::new();
        for spelt in fixture.of(system) {
            if let Some(why) = made.lacks(spelt) {
                eprintln!("passed over: {} ({}): {why}", spelt.kind, spelt.folder);
                continue;
            }
            let reported = folder(&values.fill(&spelt.folder));
            let said = if spelt.made == "bind mount" {
                match resolve_bound(home.folder(), &reported, &mut group) {
                    Ok(said) => said,
                    Err(why) => {
                        eprintln!("passed over: {} ({}): {why}", spelt.kind, spelt.folder);
                        continue;
                    }
                }
            } else {
                let said = Disk.resolve(&reported);
                // A file of this node that names the folder has it read one link at a time, and learns
                // the same of it. No file may name one through the folder of a process, which the
                // kernel reads in a way of its own.
                let named = if reported.as_str().starts_with("/proc/") {
                    Resolution::default()
                } else {
                    said.clone()
                };
                assert_eq!(
                    Disk.resolve_named(&reported, &folder(text_of(home.folder()))),
                    named,
                    "{} ({}) as a file names it: Resolve::resolve_named in crates/hive-store/src/ingest/places/mod.rs",
                    spelt.kind,
                    spelt.folder
                );
                said
            };
            let resolved = said.resolved.clone().unwrap_or_else(|| {
                panic!("{} ({}) resolves: {RESOLVER}", spelt.kind, spelt.folder)
            });
            let recorded = folder(&values.fill(&spelt.resolved));
            assert_eq!(
                Spelling::of(system, &resolved).key(),
                Spelling::of(system, &recorded).key(),
                "{} ({}) resolves to the folder that the fixture recorded: {RESOLVER}",
                spelt.kind,
                spelt.folder
            );
            let source = spelt.source.as_ref().map(|source| values.fill(source));
            assert_eq!(
                said.source, source,
                "{} ({}) has the source that the fixture recorded: {RESOLVER}",
                spelt.kind, spelt.folder
            );
            let recorded = record(system, node, &reported, said);
            if spelt.made == "bind mount" {
                views.insert(recorded.workspace);
            }
            records.push(recorded);
        }
        assert!(
            records.len() >= 6,
            "the spellings that need nothing are made on every system"
        );
        let numbered: Vec<(usize, &Recorded)> = records.iter().enumerate().collect();
        let tree = tree_of(&make, node, &numbered);
        let place = Spelling::of(system, &folder(&values.fill(&fixture.places[&system])));
        let least = records
            .iter()
            .min_by_key(|recorded| recorded.workspace)
            .expect("a record");
        let key = if views.contains(&least.workspace) {
            let resolved = least.resolved.as_ref().expect("a bind mount resolves");
            Spelling::of(system, resolved).key().to_owned()
        } else {
            place.key().to_owned()
        };
        for recorded in &records {
            let shown = tree
                .place(recorded.workspace)
                .expect("a recorded workspace is placed");
            assert_eq!(
                (shown.key.as_str(), shown.workspace),
                (key.as_str(), least.workspace),
                "{:?} is in the place of the fixture, shown by its least workspace: {PLACES}",
                recorded.folder
            );
        }
        assert!(group.left().is_empty(), "{:?}", group.left());
    }
    case(memory);
}

/// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which needs no
/// right.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a link");
    #[cfg(windows)]
    {
        let made = Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .args([link, target])
            .output()
            .expect("mklink runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// Where a failure of the search for a checkout is mended.
#[cfg(windows)]
const SEARCH: &str = "checkout_of in crates/hive-store/src/ingest/places/disk.rs";

/// Where a failure of the question what stands at a path is mended.
const STANDS: &str = "Disk::stands in crates/hive-store/src/ingest/places/disk.rs";

/// What stands at a path is said of the path itself: a link gives its text, also one that leads to
/// nothing, and what it leads to is not asked for.
#[test]
fn a_link_on_the_disk_is_said_as_a_link_and_not_as_what_it_leads_to() {
    let home = Home::new("links").expect("a home of the test");
    let root = canonical(home.folder()).expect("the home resolves");
    let (near, gone) = (root.join("near"), root.join("gone"));
    for made in [near.join("app"), gone.clone()] {
        std::fs::create_dir_all(made).expect("the folder is made");
    }
    std::fs::write(root.join("file"), "text").expect("written");
    link_folder(&near, &root.join("link"));
    link_folder(&gone, &root.join("dangling"));
    std::fs::remove_dir(&gone).expect("the folder is taken away");

    let stands = |name: &str| Disk.stands(text_of(&root.join(name)));
    for (name, leads) in [("link", &near), ("dangling", &gone)] {
        let said = stands(name);
        let Stands::Link(text) = &said else {
            panic!("{name} is said as {said:?} and not as a link: {STANDS}");
        };
        let key = |text: &str| Spelling::of(System::here(), &folder(text)).key().to_owned();
        assert_eq!(key(text), key(text_of(leads)), "{name}: {STANDS}");
    }
    assert_eq!(stands("near"), Stands::Folder, "{STANDS}");
    assert_eq!(stands("file"), Stands::File, "{STANDS}");
    assert_eq!(stands("gone"), Stands::Nothing, "{STANDS}");

    // A checkout whose files of git lead through the link.
    std::fs::create_dir_all(root.join("wt")).expect("the folder is made");
    std::fs::write(root.join("wt/.git"), "gitdir: ../link/app\n").expect("written");
    std::fs::write(near.join("app/commondir"), "../../link\n").expect("written");
    let said = Disk.resolve(&folder(text_of(&root.join("wt"))));
    let key = |folder: &Folder| Spelling::of(System::here(), folder).key().to_owned();
    assert_eq!(
        (
            said.checkout.as_ref().map(key),
            said.repository.as_ref().map(key)
        ),
        (
            Some(key(&folder(text_of(&root.join("wt"))))),
            Some(key(&folder(text_of(&near))))
        ),
        "the files of git lead through a link on this node: checkout_of in crates/hive-store/src/ingest/places/disk.rs"
    );

    let named = Disk.resolve_named(
        &folder(text_of(&root.join("link").join("app"))),
        &folder(text_of(&root)),
    );
    assert_eq!(
        named,
        Disk.resolve(&folder(text_of(&near.join("app")))),
        "a link on this node is followed"
    );
}

/// Windows leaves out the blanks and dots at the end of a path, and not those of a name in its middle.
/// So a link of such a name is asked for as the folder beside it, and what lies below it through the
/// link. Nothing of such a path is asked for where a file names it. The link leads to a folder of this
/// node here.
#[cfg(windows)]
#[test]
fn a_link_whose_name_windows_reads_in_two_ways_is_not_gone_through() {
    let home = Home::new("twofold").expect("a home of the test");
    let root = canonical(home.folder()).expect("the home resolves");
    let exact = |name: &str| format!(r"\\?\{}\{name}", root.display());
    for made in ["plain", "plain/app", "away/app", "wt"] {
        std::fs::create_dir_all(root.join(made)).expect("the folder is made");
    }
    std::fs::write(root.join("away/app/commondir"), ".\n").expect("written");
    let beside = folder(text_of(&root));
    let resolves = |path: &str| canonical(&root.join(path));
    for name in ["plain ", "plain..", "plain. ", "plain  "] {
        link_folder(&root.join("away"), &root.join("made"));
        std::fs::rename(exact("made"), exact(name)).expect("the junction is renamed");

        // The system reads the name in both ways, or this test holds nothing.
        assert_eq!(resolves(name), resolves("plain"), "{name:?} at the end");
        let below = format!(r"{name}\app");
        assert_eq!(
            resolves(&below),
            resolves(r"away\app"),
            "{name:?} in the middle"
        );

        for path in [name, &below] {
            let named = folder(text_of(&root.join(path)));
            let said = Disk.resolve_named(&named, &beside);
            assert_eq!(said, Resolution::default(), "{path:?}: {STANDS}");
        }
        std::fs::write(root.join("wt/.git"), format!("gitdir: ../{name}/app\n")).expect("written");
        let said = Disk.resolve(&folder(text_of(&root.join("wt"))));
        assert_eq!(
            (said.checkout, said.repository),
            (None, None),
            "{name:?}: {STANDS}"
        );
        std::fs::remove_dir(exact(name)).expect("the junction is taken away");
    }
    // One dot at the end is left out everywhere, so both ways lead to one folder.
    let named = |name: &str| folder(text_of(&root.join(name)));
    let said = Disk.resolve_named(&named(r"plain.\app"), &beside);
    assert_eq!(
        said,
        Disk.resolve(&named(r"plain\app")),
        "one dot at the end"
    );
}

/// A session may work in a folder below such a name. It has no checkout then, and never the one of a
/// folder above, though git finds the checkout that lies there itself.
#[cfg(windows)]
#[test]
fn a_folder_below_a_name_that_windows_reads_in_two_ways_has_no_checkout() {
    let home = Home::new("below-twofold").expect("a home of the test");
    let root = canonical(home.folder()).expect("the home resolves");
    let exact = |name: &str| format!(r"\\?\{}\{name}", root.display());
    for made in [".git", r"plain\shop\.git", r"plain\shop\app", r"plain\bare"] {
        std::fs::create_dir_all(root.join(made)).expect("the folder is made");
    }
    let resolve = |path: &str| Disk.resolve(&folder(path));
    let key = |folder: &Folder| Spelling::of(System::here(), folder).key().to_owned();
    let whole = |path: &str| key(&folder(text_of(&root.join(path))));
    for (below, checkout) in [
        ("shop", r"plain\shop"),
        (r"shop\app", r"plain\shop"),
        ("bare", ""),
    ] {
        let said = resolve(text_of(&root.join("plain").join(below)));
        let found = said.checkout.as_ref().map(key);
        assert_eq!(found, Some(whole(checkout)), "{below}: {SEARCH}");
    }
    for name in ["foo ", "foo.."] {
        std::fs::rename(exact("plain"), exact(name)).expect("the folder is renamed");
        for below in ["shop", r"shop\app", "bare"] {
            let below = format!(r"{name}\{below}");
            for path in [text_of(&root.join(&below)), &exact(&below)] {
                let said = resolve(path);
                assert!(said.resolved.is_some(), "{path:?} resolves");
                assert_eq!(
                    (said.checkout, said.repository),
                    (None, None),
                    "{path:?}: {SEARCH}"
                );
            }
        }
        std::fs::rename(exact(name), exact("plain")).expect("the folder is renamed back");
    }
}

/// Two worktrees of one repository are two places, each its own checkout, with one repository.
#[test]
fn the_worktrees_of_one_repository_are_two_places_of_one_repository() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let system = System::here();
        let node = node();
        let home = Home::new("worktrees").expect("a home of the test");
        let root = canonical(home.folder()).expect("the home resolves");
        // As git makes a worktree: the common folder `.git` of the checkout `shopfront`, the folder of
        // the worktree in it with `commondir` and `gitdir`, and the `.git` file of the worktree that
        // names that folder.
        let main = root.join("shopfront");
        let common = main.join(".git");
        let admin = common.join("worktrees").join("feature");
        let feature = root.join("feature");
        for made in [main.join("src"), admin.clone(), feature.join("src")] {
            std::fs::create_dir_all(made).expect("the folder is made");
        }
        let as_git_writes = |path: &Path| text_of(path).replace('\\', "/");
        std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n").expect("written");
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/feature\n").expect("written");
        std::fs::write(admin.join("commondir"), "../..\n").expect("written");
        std::fs::write(
            admin.join("gitdir"),
            format!("{}\n", as_git_writes(&feature.join(".git"))),
        )
        .expect("written");
        std::fs::write(
            feature.join(".git"),
            format!("gitdir: {}\n", as_git_writes(&admin)),
        )
        .expect("written");

        let key = |path: &Path| {
            Spelling::of(system, &folder(text_of(path)))
                .key()
                .to_owned()
        };
        let key_of = |found: &Option<Folder>| {
            let found = found.as_ref().expect("a folder of a checkout is said");
            Spelling::of(system, found).key().to_owned()
        };
        let in_main = folder(text_of(&main.join("src")));
        let in_feature = folder(text_of(&feature.join("src")));
        let main_said = Disk.resolve(&in_main);
        let feature_said = Disk.resolve(&in_feature);
        assert_eq!(
            (key_of(&main_said.checkout), key_of(&main_said.repository)),
            (key(&main), key(&common)),
            "a checkout with a .git folder is its own repository: checkout_of in crates/hive-store/src/ingest/places/disk.rs"
        );
        assert_eq!(
            (
                key_of(&feature_said.checkout),
                key_of(&feature_said.repository)
            ),
            (key(&feature), key(&common)),
            "a worktree's .git file leads to the common folder of its repository: checkout_of in crates/hive-store/src/ingest/places/disk.rs"
        );

        let records = [
            record(system, node, &in_main, main_said),
            record(system, node, &in_feature, feature_said.clone()),
        ];
        let tree = tree_of(&make, node, &[(0, &records[0]), (1, &records[1])]);
        let one = tree.place(records[0].workspace).expect("placed");
        let other = tree.place(records[1].workspace).expect("placed");
        assert_ne!(one.key, other.key, "two worktrees are two places: {PLACES}");
        assert_eq!(
            one.repository, other.repository,
            "of one repository: {PLACES}"
        );
        assert_eq!(key_of(&other.checkout), key(&feature));

        // A worktree whose .git file names its folder relative to itself, as git writes it where it is
        // asked to, is read the same.
        std::fs::write(
            feature.join(".git"),
            "gitdir: ../shopfront/.git/worktrees/feature\n",
        )
        .expect("written");
        assert_eq!(
            Disk.resolve(&in_feature),
            feature_said,
            "a gitdir relative to the folder of the .git file: checkout_of in crates/hive-store/src/ingest/places/disk.rs"
        );
    }
    case(memory);
}

/// A pipe in the place of the `.git` file of a worktree, or of its `commondir`, is not read, and nobody
/// waits for a writer of it: the folder then lies in no checkout.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_place_of_a_file_of_git_is_not_waited_for() {
    let mut group = Group::new();
    let home = Home::new("places-pipe").expect("a home of the test");
    let root = canonical(home.folder()).expect("it resolves");
    let (feature, admin) = (
        root.join("feature"),
        root.join("main/.git/worktrees/feature"),
    );
    std::fs::create_dir_all(&feature).expect("made");
    std::fs::create_dir_all(&admin).expect("made");
    let mut pipe = |at: &Path| {
        let mut command = Command::new("mkfifo");
        command.arg(at);
        let (ended, _) = run(&mut group, "mkfifo", command).expect("it ran");
        assert!(at.symlink_metadata().is_ok(), "no pipe was made: {ended:?}");
    };
    let named = "gitdir: ../main/.git/worktrees/feature\n";
    std::fs::write(feature.join(".git"), named).expect("written");
    let in_feature = folder(text_of(&feature));
    assert!(Disk.resolve(&in_feature).checkout.is_some());
    pipe(&admin.join("commondir"));
    let stands = Disk.stands(text_of(&admin.join("commondir")));
    assert_eq!(stands, hive_core::place::links::Stands::Other);
    assert_eq!(Disk.resolve(&in_feature).checkout, None, "{RESOLVER}");
    std::fs::remove_file(feature.join(".git")).expect("removed");
    pipe(&feature.join(".git"));
    assert_eq!(Disk.resolve(&in_feature).checkout, None, "{RESOLVER}");
    assert!(group.left().is_empty(), "{:?}", group.left());
}

/// On Windows a folder of a drive and the same folder seen through WSL are one folder only where
/// both show the same files: the same names, each last written in the same second. Two folders of
/// a temporary home stand for the two views here, on every system, since a runner may have no
/// WSL, or one that does not show its drives to Windows.
#[test]
fn two_views_of_a_folder_show_the_same_files_where_their_names_and_seconds_agree() {
    use std::time::SystemTime;

    use hive_store::ingest::places::disk::same_files;

    let home = Home::new("same-files").expect("a home of the test");
    let one = home.folder().join("one");
    let other = home.folder().join("other");
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_893_484_800);
    for view in [&one, &other] {
        std::fs::create_dir(view).expect("the folder is made");
        let notes = std::fs::File::create(view.join("notes.txt")).expect("the file is made");
        notes.set_modified(at).expect("the time of the file is set");
    }
    let notes = std::fs::OpenOptions::new()
        .write(true)
        .open(other.join("notes.txt"))
        .expect("the file opens");
    let held = "same_files in crates/hive-store/src/ingest/places/disk.rs";
    assert!(
        same_files(&one, &other),
        "the same names, each last written in the same second: {held}"
    );
    notes
        .set_modified(at + Duration::from_millis(400))
        .expect("the time of the file is set");
    assert!(
        same_files(&one, &other),
        "a name last written later within the same second: {held}"
    );
    notes
        .set_modified(at + Duration::from_secs(1))
        .expect("the time of the file is set");
    assert!(
        !same_files(&one, &other),
        "a name last written in another second: {held}"
    );
    notes.set_modified(at).expect("the time of the file is set");
    std::fs::create_dir(other.join("more")).expect("the folder is made");
    assert!(
        !same_files(&one, &other),
        "a name that one of them does not hold: {held}"
    );
    assert!(
        !same_files(&one, &home.folder().join("gone")),
        "a folder that does not read: {held}"
    );
}

/// A folder that no longer resolves is placed by its spelling, and still joins a resolved record
/// of the same key. A relative folder is not resolved, and a resolved folder is given as its system
/// spells it.
#[test]
fn a_folder_that_is_gone_is_placed_by_its_spelling() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let system = System::here();
        let node = node();
        let home = Home::new("gone").expect("a home of the test");
        let root = canonical(home.folder()).expect("the home resolves");
        assert_eq!(
            Spelling::of(system, &folder(text_of(&root))).text(),
            text_of(&root),
            "a resolved folder spells itself, on Windows without the prefix of a verbatim path: canonical in crates/hive-store/src/ingest/places/disk.rs"
        );
        let shopfront = root.join("src").join("shopfront");
        std::fs::create_dir_all(&shopfront).expect("the folder is made");
        let there = folder(text_of(&shopfront));
        let there_said = Disk.resolve(&there);
        assert!(
            there_said.resolved.is_some(),
            "a folder that is there resolves"
        );

        std::fs::remove_dir(&shopfront).expect("the folder is removed");
        // Another spelling of the folder: with a separator at the end, and where names have no case,
        // in upper case.
        let separator = if system == System::Windows { '\\' } else { '/' };
        let spelt = match system {
            System::Linux => format!("{}{separator}", text_of(&shopfront)),
            System::Windows | System::MacOs => {
                format!("{}{separator}", text_of(&shopfront).to_uppercase())
            }
        };
        let gone = folder(&spelt);
        let gone_said = Disk.resolve(&gone);
        assert_eq!(
            gone_said,
            Resolution::default(),
            "a folder that is gone resolves to nothing: {RESOLVER}"
        );
        // A relative folder resolves to nothing either, though one of its name stands in the folder
        // that the test runs in: it is relative to the folder of the program that reported it, which
        // the daemon does not know.
        assert!(
            Path::new("tests").is_dir(),
            "cargo runs the tests of a crate in the folder of the crate"
        );
        assert_eq!(
            Disk.resolve(&folder("tests")),
            Resolution::default(),
            "a relative folder is not resolved: {RESOLVER}"
        );

        let gone_record = record(system, node, &gone, gone_said);
        let alone = tree_of(&make, node, &[(0, &gone_record)]);
        let spelling = Spelling::of(system, &gone);
        let place = alone.place(gone_record.workspace).expect("placed");
        assert_eq!(
            (place.key.as_str(), place.folder.as_str()),
            (spelling.key(), spelling.text()),
            "a folder that did not resolve is placed by the spelling of the folder as reported: {PLACES}"
        );

        let there_record = record(system, node, &there, there_said.clone());
        // A session in the resolved spelling, so that its workspace shows the place.
        let mut log = Log::new(node);
        log.record(0, &there_record);
        log.record(1, &gone_record);
        log.session(2, 1, there_record.workspace);
        let both = follow(&make, &log.texts);
        let shown = both.place(there_record.workspace).expect("placed");
        assert_eq!(
            both.place(gone_record.workspace).as_ref(),
            Some(&shown),
            "a folder that is gone joins a resolved record of its key: {PLACES}"
        );
        assert_eq!(
            Some(&shown.folder),
            there_said.resolved.as_ref(),
            "the place is shown by the record of the workspace of its session, resolved: {PLACES}"
        );
    }
    case(memory);
}

/// A placement shows the workspace of the earliest start of a session in its place, whichever
/// spelling of the place its session named, the placement observed at the start and a chosen one
/// alike, and never the workspace of the earliest record. A workspace alone in its place shows
/// itself, and so does one that no record places. A start of a session that comes later in the log
/// and is earlier in time moves what the others show, and the tree reads each log in every order
/// of arrival.
#[test]
fn a_placement_shows_the_workspace_of_the_earliest_session_of_its_place() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let node = node();
        let system = System::Windows;
        let named = folder(r"C:\src\shopfront");
        let first = folder("c:/src/shopfront/");
        let alone = folder(r"D:\src\next");
        let unrecorded = folder(r"C:\src\elsewhere");
        let id = |folder: &Folder| folder.workspace(node);
        let mut log = Log::new(node);
        log.record(5, &record(system, node, &named, Resolution::default()));
        log.record(4, &record(system, node, &alone, Resolution::default()));
        let in_named = log.session(10, 1, id(&named));
        log.enforced(12, in_named, id(&named));
        let in_alone = log.session(14, 2, id(&alone));
        let in_unrecorded = log.session(16, 3, id(&unrecorded));
        let before = log.texts.clone();
        log.record(3, &record(system, node, &first, Resolution::default()));
        let recorded = log.texts.clone();
        let in_first = log.session(8, 4, id(&first));

        // The workspace of each placement that the session ran with, and of its record.
        let shown = |tree: &Tree, ids: Ids| -> Vec<WorkspaceId> {
            let sessions = tree.sessions(ids.agent);
            let session = sessions
                .iter()
                .find(|session| session.id == ids.session)
                .expect("the tree holds the session");
            tree.placements(ids.session)
                .iter()
                .map(|(_, placement)| placement.workspace())
                .chain([session.placement.workspace()])
                .collect()
        };
        let tree = follow(&make, &before);
        assert_eq!(
            shown(&tree, in_named),
            [id(&named); 3],
            "before the record of another spelling, the session shows the workspace that it named: {TREE}"
        );
        let tree = follow(&make, &recorded);
        assert_eq!(
            tree.place(id(&first)).map(|place| place.workspace),
            Some(id(&named)),
            "an earlier record of another spelling, in which no session started, does not show the place: {PLACES}"
        );
        assert_eq!(shown(&tree, in_named), [id(&named); 3]);
        let tree = follow(&make, &log.texts);
        assert_eq!(
            tree.place(id(&named)).map(|place| place.workspace),
            Some(id(&first)),
            "the earliest start of a session in the place shows it: {PLACES}"
        );
        assert_eq!(
            shown(&tree, in_named),
            [id(&first); 3],
            "a placement shows the workspace of the earliest session of its place: {TREE}"
        );
        assert_eq!(shown(&tree, in_first), [id(&first); 2]);
        assert_eq!(
            shown(&tree, in_alone),
            [id(&alone); 2],
            "a workspace alone in its place shows itself: {TREE}"
        );
        assert_eq!(
            shown(&tree, in_unrecorded),
            [id(&unrecorded); 2],
            "a workspace that no record places shows itself: {TREE}"
        );
    }
    case(memory);
}
