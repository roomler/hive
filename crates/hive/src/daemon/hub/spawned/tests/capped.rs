//! The budget that the person sets by a command (the module doc of `placing/setting.rs`): of which sessions the
//! command may be, by what the daemon holds as it comes, and what becomes of the item of a cap that is reached.

use hive_api::contract::door::Asked;
use hive_registry::file::Root;

use super::*;
use crate::daemon::holder::Whose;
use crate::daemon::placing::door::testing::by_the_files;

/// Where the rules are stated.
const SETTING: &str = "the module doc of crates/hive/src/daemon/placing/setting.rs";

/// The command that takes the budget of the project `n` away, from a sender that belongs to no session: the status of
/// the refusal, or `None` where it is taken as the person's. It names its id where `is_named` says so.
fn judged(played: &Played, n: u8, is_named: bool) -> Option<u16> {
    let (host, token) = (format!("127.0.0.1:{PORT}"), played.hubbed.token.clone());
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", token.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000f1"),
    ];
    let asked = Asked {
        method: "POST",
        path: "/v1/budgets",
        headers: &headers[..if is_named { 3 } else { 2 }],
    };
    let body = sets(&of_project(n), None);
    let hub = &played.hubbed.hub;
    assert!(hub.asks_whose(&asked, body.as_bytes()).is_some(), "asked");
    let refused = hub.not_the_persons(&asked, body.as_bytes(), Whose::NoSession);
    refused.map(|answer| answer.status)
}

/// The person gives the hub these projects, and the files say what they say.
fn define(played: &mut Played, projects: Vec<Project>) {
    let world = World {
        projects: vec![(None, projects)],
        accounts: Homely::accounts(),
        ..first_world()
    };
    let prices = Some(played.home.prices());
    played.hubbed.hub.define(world, prices);
}

/// The files of a home that a test reads anew.
struct Moves {
    registry: Arc<Mutex<Registry>>,
    home: std::path::PathBuf,
    /// The project files of the checkouts that did not answer since the start.
    away: Arc<Mutex<Vec<(ProjectId, String)>>>,
}

impl Grounds for Moves {
    fn stands(&self, _: Option<&Place>) -> Stands {
        let not = Not {
            home: &self.home,
            person: None,
        };
        let none = (None, &Worktrees::default());
        files::stands(&self.registry, &Disk, not, none, &mut || {}, &by_the_files)
    }

    fn unread(&self) -> Vec<(ProjectId, String)> {
        lock(&self.away).clone()
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        types::of(&Disk, place, config, &[])
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        of_shop(project, here)
    }
}

/// The person moves the project of a session below another one, or puts a new one above it, and caps that one. The
/// budget holds the next worker of the session, so it is about the session from then on, and not from that worker on.
#[test]
fn a_budget_is_about_a_session_as_soon_as_its_project_stands_below() {
    let project = world::project_of_tree;
    let was = || {
        vec![
            project(1, "shop", None),
            project(2, "web", Some(1)),
            project(3, "till", None),
        ]
    };
    let moved = vec![
        project(1, "shop", None),
        project(2, "web", Some(3)),
        project(3, "till", None),
    ];
    let below_a_group = vec![
        project(1, "shop", Some(3)),
        project(2, "web", Some(1)),
        project(3, "till", None),
    ];
    for now in [moved, below_a_group] {
        let mut played = played(Homely::new("capped-by-the-tree"), Some(Level::Enforce));
        define(&mut played, was());
        played.spawns("toolu_1");
        assert_eq!(judged(&played, 1, true), Some(422), "{SETTING}");
        assert_eq!(judged(&played, 3, true), None, "another project: {SETTING}");
        define(&mut played, now);
        assert_eq!(judged(&played, 3, true), Some(422), "{SETTING}");
        assert_eq!(played.sets(1, &of_project(3), Some(1)).0, 202, "{SETTING}");
        let told = played.spawns("toolu_2");
        assert_eq!(told["permissionDecision"], "deny", "{SETTING}: {told}");
    }
}

/// As by the tree, so by the files, which may say it before a tree does.
#[test]
fn a_budget_is_about_a_session_as_soon_as_a_file_puts_its_project_below() {
    let home = Homely::new("capped-by-a-file");
    let till = world::declares(3, "name = \"till\"\n");
    home.writes("projects/till/project.toml", &till);
    let registry = Arc::new(Mutex::new(home.registry()));
    let grounds = Moves {
        registry: Arc::clone(&registry),
        home: home.home.folder().to_owned(),
        away: Arc::default(),
    };
    let tree = hive_registry::kinds::project::tree(&home.registry().current()).projects;
    let mut played = played(home, Some(Level::Enforce));
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(grounds));
    define(&mut played, tree);
    played.spawns("toolu_1");
    assert_eq!(judged(&played, 3, true), None, "{SETTING}");
    let was = played.home.home.folder().join("projects/shop/web");
    std::fs::remove_dir_all(was).expect("a folder of a test goes");
    let web = world::declares(2, "");
    played.home.writes("projects/till/web/project.toml", &web);
    *lock(&registry) = played.home.registry();
    assert_eq!(judged(&played, 3, true), Some(422), "{SETTING}");
    // The one that it left holds the work until the daemon starts again, and the answer names its cap as well.
    assert_eq!(judged(&played, 1, true), Some(422), "{SETTING}");
    for n in [1, 3] {
        assert_eq!(played.sets(n, &of_project(n), Some(7)).0, 202, "{SETTING}");
    }
    let (_, answer) = played.sets(2, &of_project(2), Some(7));
    let binds = answer["binds"].as_array().expect("the caps");
    let named: Vec<_> = binds.iter().map(|one| one["place"].clone()).collect();
    assert_eq!(named, [of_project(1), of_project(3)], "{SETTING}");
}

/// The files of `home`, where the main checkout of the worktree [`OTHER`] declares the project 1.
fn in_worktree(home: &Homely, asked: &Arc<AtomicUsize>) -> Ground {
    let registry = home.registry();
    let current = registry.current();
    let files = current.all::<ProjectKind>();
    let main = files.iter().find(|one| one.definition.id == project_id(1));
    let main = main.expect("the file of the project 1").origin.clone();
    Ground {
        registry: Mutex::new(registry),
        home: home.home.folder().to_owned(),
        asked: Arc::clone(asked),
        worktree: Some((OTHER, main)),
    }
}

/// A session `s2` runs in the worktree [`OTHER`] without a project file, whose main checkout declares the project 1 of
/// `home`. The place of no session was asked.
fn in_a_worktree(home: Homely, level: Option<Level>) -> Played {
    let mut played = played(home, level);
    let ground = in_worktree(&played.home, &played.asked);
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(ground));
    // The run of a session in a folder that declares none is of the project for unfiled work.
    let mut projects = vec![super::super::super::unfiled(
        played.hubbed.hub.ingest.home().unfiled,
    )];
    projects.extend(world::tree_of_projects());
    projects.push(world::project_of_tree(3, "till", None));
    define(&mut played, projects);
    played.spawns("toolu_1");
    played.posts(json!({ "hook_event_name": "SessionEnd", "reason": "other" }));
    assert_eq!(judged(&played, 1, true), None, "no session runs: {SETTING}");
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": OTHER,
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    played
}

/// The run that started last.
fn last_run(played: &Played) -> Value {
    let events = played.events();
    let is_start = |event: &&Event| matches!(event.data, Data::RunStarted(_));
    let last = events.iter().rfind(is_start).expect("a run");
    json!({ "kind": "run", "run": last.run })
}

/// What an answer says where the folder of `run` was not asked.
fn folder_of(run: &Value) -> Value {
    json!([{ "kind": "run_folder", "run": run["run"] }])
}

/// How many events set a budget.
fn were_set(played: &Played) -> usize {
    let events = played.events();
    let of = events.iter();
    of.filter(|event| matches!(event.data, Data::BudgetSet(_)))
        .count()
}

/// The main checkout beside a worktree may declare any project, so until the daemon asked for the place of a session
/// the budget of each may hold it.
#[test]
fn the_budget_of_each_project_may_hold_a_session_whose_place_was_not_asked() {
    let played = in_a_worktree(Homely::new("capped-in-a-worktree"), Some(Level::Enforce));
    for n in [1, 3] {
        assert_eq!(judged(&played, n, true), Some(422), "{n}: {SETTING}");
    }
    let reading = played.hubbed.hub.learns_ahead();
    let reading = reading.expect("the place of the session is to be asked");
    assert_eq!(reading.learns(), Some(true), "it is asked");
    let after = [1, 3].map(|n| judged(&played, n, true));
    assert_eq!(after, [Some(422), None], "{SETTING}");
}

/// [`Ground`], where the first look at the place [`OTHER`] misses what stands there.
struct Blinks {
    ground: Ground,
    /// The own checkout of the place by that look, or `None` where it finds nothing that stands.
    own: Option<Origin>,
    /// How many looks were made there.
    looks: AtomicUsize,
}

impl Grounds for Blinks {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let stands = self.ground.stands(place);
        if stands.mains.is_empty() || self.looks.fetch_add(1, Ordering::SeqCst) > 0 {
            return stands;
        }
        Stands {
            mains: Vec::new(),
            is_nowhere: self.own.is_none(),
            own: self.own.clone(),
            ..stands
        }
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        self.ground.types(place, config)
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        self.ground.folders(project, here)
    }
}

/// A place is asked once, so one look that failed there does not leave it as one at which nothing stands, nor as one
/// whose own checkout is not known.
#[test]
fn a_place_at_which_one_look_failed_is_looked_at_once_more() {
    let no_root = Origin::Root(Root::Repository(OTHER.into()));
    for own in [None, Some(no_root)] {
        let case = format!("{own:?}: the module doc of crates/hive/src/daemon/placing/learning.rs");
        let mut played = in_a_worktree(Homely::new("capped-blinks"), Some(Level::Enforce));
        let blinks = Arc::new(Blinks {
            ground: in_worktree(&played.home, &played.asked),
            own,
            looks: AtomicUsize::new(0),
        });
        let placing = played.hubbed.hub.placing.as_mut();
        placing.expect("the hub places workers").grounds = Arc::clone(&blinks) as Arc<dyn Grounds>;
        let reading = played.hubbed.hub.learns_ahead();
        let reading = reading.expect("the place of the session is to be asked");
        assert_eq!(reading.learns(), Some(true), "it is asked");
        assert_eq!(blinks.looks.load(Ordering::SeqCst), 2, "{case}");
        let after = [1, 3].map(|n| judged(&played, n, true));
        assert_eq!(after, [Some(422), None], "{case}");
    }
}

/// A command that names no id is refused by its route as every other one, also for a place that nothing names.
#[test]
fn a_command_for_no_place_that_names_no_id_is_refused_for_the_id() {
    let mut played = played(Homely::new("capped-no-id"), Some(Level::Enforce));
    assert_eq!(judged(&played, 9, true), Some(404), "{SETTING}");
    assert_eq!(judged(&played, 9, false), None, "{SETTING}");
    let (host, token) = (format!("127.0.0.1:{PORT}"), played.hubbed.token.clone());
    let body = sets(&of_project(9), None);
    let request = Request {
        method: "POST",
        path: "/v1/budgets",
        query: "",
        headers: &[("Host", host.as_str()), ("Authorization", token.as_str())],
        body: body.as_bytes(),
    };
    let Served::Whole(answer) = played.hubbed.hub.serve(&request) else {
        panic!("a command without its id waits for nothing");
    };
    let words = String::from_utf8_lossy(&answer.body);
    assert_eq!(answer.status, 400, "{words}: {SETTING}");
    assert!(words.contains("Hive-Command"), "{words}: {SETTING}");
}

/// A project file and a command give a project the same cap, and one item says that it is reached. It goes with the
/// command that gives another cap, and the next work that the file refuses raises it anew: one waits at a time. That is
/// so as well while the place of another session was not asked.
#[test]
fn one_item_waits_where_a_file_and_a_command_gave_the_same_cap() {
    for is_asked in [true, false] {
        one_item_waits(is_asked);
    }
}

/// The case above, where each place was asked before the cap changed or (`is_asked`) one was not.
fn one_item_waits(is_asked: bool) {
    let home = for_one("capped-twice");
    let cap = home.price("opus") + 1;
    let mut played = played_in(VERSION, home, Some(Level::Enforce), true);
    let shop = of_project(1);
    assert_eq!(played.sets(1, &shop, Some(cap)).0, 202, "{SETTING}");
    played.spawns("toolu_1");
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    played.spawns("toolu_2");
    let count = |played: &Played| {
        let events = played.events();
        let of = |is: fn(&Data) -> bool| events.iter().filter(|one| is(&one.data)).count();
        [
            of(|data| matches!(data, Data::BudgetReached(_))),
            of(|data| matches!(data, Data::NeedsYouRaised(_))),
            of(|data| matches!(data, Data::NeedsYouWithdrawn(_))),
        ]
    };
    assert_eq!(count(&played), [1, 1, 0], "{SETTING}");
    let raised = if is_asked {
        played.sets(2, &shop, Some(cap * 100))
    } else {
        played.session = "s2";
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": "/work/new",
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        played.session = "s1";
        played.sets_at_once(2, &shop, Some(cap * 100))
    };
    assert_eq!(raised.0, 202, "{SETTING}: {}", raised.1);
    let unweighed = raised.1["unweighed"].as_array().map(Vec::len);
    assert_eq!(unweighed, Some(usize::from(!is_asked)), "{SETTING}");
    assert_eq!(count(&played), [1, 1, 1], "{is_asked}: {SETTING}");
    for call in ["toolu_3", "toolu_4"] {
        let told = played.spawns(call);
        assert_eq!(told["permissionDecision"], "deny", "{SETTING}: {told}");
        assert_eq!(count(&played), [2, 2, 1], "{call}: {SETTING}");
    }
    // Of the cap of the file, which stands, nothing goes with a cap that the command never gave.
    assert_eq!(played.sets(3, &shop, None).0, 202, "{SETTING}");
    assert_eq!(count(&played), [2, 2, 1], "{SETTING}");
}

/// Nothing stands at the folder of a session, as on a drive that is away. The place counts as asked, and what its files
/// say is not known, so the answer for its run names it. The one for a project does not: the folder may be gone for good.
#[test]
fn a_run_at_whose_folder_nothing_stands_is_named_for_its_own_budget() {
    let home = Homely::new("capped-nowhere");
    let mut played = played(home, Some(Level::Enforce));
    let grounds = Checkouts::of(&played);
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(grounds));
    // The run of a session in a folder that declares none is of the project for unfiled work.
    let mut projects = vec![super::super::super::unfiled(
        played.hubbed.hub.ingest.home().unfiled,
    )];
    projects.extend(world::tree_of_projects());
    define(&mut played, projects);
    let there = last_run(&played);
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/gone",
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let gone = last_run(&played);
    assert_ne!(gone, there, "{SETTING}");
    for (n, place, unweighed) in [
        (1, &gone, folder_of(&gone)),
        (2, &there, json!([])),
        (3, &of_project(1), json!([])),
    ] {
        let (status, answer) = played.sets(n, place, Some(1));
        assert_eq!(status, 202, "{answer}: {SETTING}");
        assert_eq!(answer["unweighed"], unweighed, "{n}: {SETTING}");
    }
}

/// The drive of two sessions was away as their place was asked, and is back with a file that caps each run. The run of
/// which a worker is called there is named no more, since its answer names that cap from then on. The other run is named
/// until its place is asked once more.
#[test]
fn a_run_is_named_no_more_once_something_stands_at_its_folder() {
    let mut played = played(for_one("capped-back"), Some(Level::Enforce));
    let grounds = Checkouts::of(&played);
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(grounds));
    // The run of a session in a folder that declares none is of the project for unfiled work.
    let mut projects = vec![super::super::super::unfiled(
        played.hubbed.hub.ingest.home().unfiled,
    )];
    projects.extend(world::tree_of_projects());
    projects.push(world::project_of_tree(3, "till", None));
    define(&mut played, projects);
    let folder = played.home.home.folder().join("drive/work");
    let [first, second] = ["s2", "s3"].map(|session| {
        played.session = session;
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": folder.display().to_string(),
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        last_run(&played)
    });
    assert_ne!(first, second, "{SETTING}");
    let says = |played: &mut Played, n, run: &Value| {
        let (status, answer) = played.sets(n, run, Some(9_000_000));
        assert_eq!(status, 202, "{answer}: {SETTING}");
        let binds = answer["binds"].as_array().map(Vec::len);
        (binds, answer["unweighed"].clone())
    };
    let away = |run| (Some(0), folder_of(run));
    let back = || (Some(1), json!([]));
    assert_eq!(says(&mut played, 1, &first), away(&first), "{SETTING}");
    // A worker that is called while the drive is away finds nothing there.
    played.hubbed.hub.launched_by(Launched::with("s2", VERSION));
    played.session = "s2";
    played.spawns("toolu_1");
    let text = "name = \"till\"\n[limits]\nbudget_per_run_usd = 6\n";
    let file = "drive/work/.hive/project.toml";
    (played.home).writes(file, &world::declares(3, text));
    assert_eq!(says(&mut played, 2, &first), away(&first), "{SETTING}");
    played.spawns("toolu_2");
    assert_eq!(says(&mut played, 3, &first), back(), "{SETTING}");
    assert_eq!(says(&mut played, 4, &second), away(&second), "{SETTING}");
    let again = serde_json::from_value(second["run"].clone()).expect("a run");
    {
        let projections = played.hubbed.hub.projections();
        let placing = played.hubbed.hub.placing.as_ref().expect("a desk");
        lock(&placing.unlearned).again(&BTreeSet::from([again]), one_of(&projections));
    }
    assert_eq!(says(&mut played, 5, &second), back(), "{SETTING}");
}

/// The cap that a project file gave is reached, and the file gives it no more. While a checkout that declared the project
/// is away since the start, its file may give that cap, so the answer names the file and the item stays. Once the
/// checkout was read, the next command takes the item away.
#[test]
fn an_item_stays_while_a_checkout_of_the_project_is_away() {
    let home = for_one("capped-away");
    let registry = Arc::new(Mutex::new(home.registry()));
    let away = Arc::new(Mutex::new(vec![(project_id(1), "far".to_owned())]));
    let grounds = Moves {
        registry: Arc::clone(&registry),
        home: home.home.folder().to_owned(),
        away: Arc::clone(&away),
    };
    let mut played = played_in(VERSION, home, Some(Level::Enforce), true);
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(grounds));
    played.spawns("toolu_1");
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    played.spawns("toolu_2");
    let waiting = |played: &Played| {
        let events = played.events();
        let of = |is: fn(&Data) -> bool| events.iter().filter(|one| is(&one.data)).count();
        let raised = of(|data| matches!(data, Data::NeedsYouRaised(_)));
        raised - of(|data| matches!(data, Data::NeedsYouWithdrawn(_)))
    };
    assert_eq!(waiting(&played), 1, "{SETTING}");
    played.home.limits("");
    *lock(&registry) = played.home.registry();
    for (n, unweighed, waits) in [
        (1, json!([{ "kind": "project_file", "file": "far" }]), 1),
        (2, json!([]), 0),
    ] {
        let (status, answer) = played.sets(n, &of_project(1), Some(1_000_000_000));
        assert_eq!(status, 202, "{answer}: {SETTING}");
        let said = (&answer["binds"], &answer["unweighed"]);
        assert_eq!(said, (&json!([]), &unweighed), "{n}: {SETTING}");
        assert_eq!(waiting(&played), waits, "{n}: {SETTING}");
        lock(&away).clear();
    }
}

/// So does an item while the folder of a session was not asked, since a file there may give the cap. The command that
/// comes once it was asked takes the item away.
#[test]
fn an_item_stays_while_the_folder_of_a_session_was_not_asked() {
    let home = for_one("capped-unasked");
    let registry = Arc::new(Mutex::new(home.registry()));
    let grounds = Moves {
        registry: Arc::clone(&registry),
        home: home.home.folder().to_owned(),
        away: Arc::default(),
    };
    let mut played = played_in(VERSION, home, Some(Level::Enforce), true);
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(grounds));
    played.spawns("toolu_1");
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    played.spawns("toolu_2");
    let count = |played: &Played| {
        let events = played.events();
        let of = |is: fn(&Data) -> bool| events.iter().filter(|one| is(&one.data)).count();
        [
            of(|data| matches!(data, Data::NeedsYouRaised(_))),
            of(|data| matches!(data, Data::NeedsYouWithdrawn(_))),
        ]
    };
    assert_eq!(count(&played), [1, 0], "{SETTING}");
    played.home.limits("");
    *lock(&registry) = played.home.registry();
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/new",
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let run = last_run(&played);
    played.session = "s1";
    let (status, answer) = played.sets_at_once(1, &of_project(1), Some(1_000_000_000));
    assert_eq!(status, 202, "{answer}: {SETTING}");
    assert_eq!(answer["unweighed"], folder_of(&run), "{SETTING}");
    assert_eq!(count(&played), [1, 0], "{SETTING}");
    let (status, answer) = played.sets(2, &of_project(1), Some(1_000_000_000));
    assert_eq!(status, 202, "{answer}: {SETTING}");
    assert_eq!(answer["unweighed"], json!([]), "{SETTING}");
    assert_eq!(count(&played), [1, 1], "{SETTING}");
}

/// The caps of the file in the main checkout hold a run in a worktree. Before the daemon read that file a budget is
/// set all the same, and its answer says that something was not asked. The next one after that names the caps.
#[test]
fn a_budget_is_set_before_each_place_was_asked_and_its_answer_says_so() {
    let home = Homely::new("capped-to-be-asked");
    home.limits("[limits]\nbudget_per_day_usd = 60\nbudget_per_run_usd = 6\n");
    let mut played = in_a_worktree(home, Some(Level::Enforce));
    let run = last_run(&played);
    // A second run in the same worktree. The answer for a run names that one, and for a project one of the two.
    played.session = "s3";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": OTHER,
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let later = last_run(&played);
    assert_ne!(later, run, "{SETTING}");
    for (n, place, one_of) in [
        (1, &run, [&run, &run]),
        (2, &later, [&later, &later]),
        (3, &of_project(3), [&run, &later]),
    ] {
        let (status, answer) = played.sets_at_once(n, place, Some(1));
        assert_eq!((status, &answer["binds"]), (202, &json!([])), "{SETTING}");
        let said = one_of.map(folder_of).contains(&answer["unweighed"]);
        assert!(said, "{n}: {answer}: {SETTING}");
    }
    assert_eq!(were_set(&played), 3, "{SETTING}");
    // No file in a checkout holds an account.
    let listed = json!({ "kind": "account", "account": world::account_id(1) });
    let (status, answer) = played.sets_at_once(4, &listed, Some(1));
    let said = (status, &answer["binds"], &answer["unweighed"]);
    assert_eq!(said, (202, &json!([]), &json!([])), "{SETTING}");
    let (status, answer) = played.sets(5, &run, Some(1));
    assert_eq!(status, 202, "{answer}: {SETTING}");
    let binds = answer["binds"].as_array().expect("the caps");
    let caps: Vec<_> = binds.iter().map(|one| (&one["per"], &one["cap"])).collect();
    let expected = [
        (&json!("run"), &json!(6_000_000)),
        (&json!("day"), &json!(60_000_000)),
    ];
    assert_eq!(caps, expected, "{SETTING}");
    assert_eq!(answer["unweighed"], json!([]), "{SETTING}");
}

/// While the list in force does not ask the router, no reading asks a place. So the command goes through, and its
/// answer says that something could not be asked.
#[test]
fn the_answer_says_that_a_place_is_asked_by_nobody() {
    let mut played = in_a_worktree(Homely::new("capped-never-asked"), None);
    let run = last_run(&played);
    let (status, answer) = played.sets(1, &run, Some(1));
    assert_eq!(status, 202, "{answer}: {SETTING}");
    assert_eq!(answer["binds"], json!([]), "{SETTING}");
    assert_eq!(answer["unweighed"], folder_of(&run), "{SETTING}");
}

/// Of a project that the log alone names nobody knows what stands above it, and the answer says so, for the project
/// and for a run of it.
#[test]
fn the_answer_says_that_nobody_knows_what_stands_above_a_project_of_the_log_alone() {
    let home = Homely::new("capped-by-the-log");
    let web = home.home.folder().join("projects/shop/web");
    std::fs::remove_dir_all(web).expect("a folder of a test goes");
    let mut played = played(home, Some(Level::Enforce));
    // The trees that the daemon had before it started are gone with it.
    played.hubbed.hub.world = Arc::new(World {
        projects: vec![(None, vec![world::project_of_tree(1, "shop", None)])],
        accounts: Homely::accounts(),
        ..first_world()
    });
    let run = last_run(&played);
    let unknown = json!([{ "kind": "project_unknown", "project": project_id(2) }]);
    for (n, place, unweighed) in [
        (1, of_project(2), unknown.clone()),
        (2, run, unknown),
        (3, of_project(1), json!([])),
    ] {
        let (status, answer) = played.sets(n, &place, Some(9));
        assert_eq!(status, 202, "{answer}: {SETTING}");
        assert_eq!(answer["unweighed"], unweighed, "{n}: {SETTING}");
    }
}

/// Where the store does not take the event, nothing was set and nobody is told that it was refused for good: the
/// same command again sets the budget, once.
#[test]
fn a_command_that_the_store_did_not_take_goes_through_when_it_comes_again() {
    let mut played = played(Homely::new("capped-not-kept"), Some(Level::Enforce));
    let shop = of_project(1);
    assert_eq!(played.sets(1, &shop, Some(5)).0, 202, "{SETTING}");
    played.appends_fail.store(1, Ordering::SeqCst);
    assert_eq!(played.sets(2, &shop, Some(9)).0, 500, "{SETTING}");
    assert_eq!(were_set(&played), 1, "{SETTING}");
    for _ in 0..2 {
        assert_eq!(played.sets(2, &shop, Some(9)).0, 202, "{SETTING}");
        assert_eq!(were_set(&played), 2, "{SETTING}");
    }
}

/// The folder of a session never answers, and one more session starts each second. Each of ten budgets in a row is set
/// at once all the same, and each answer names the run whose folder that is.
#[test]
fn a_budget_is_set_at_once_while_a_folder_never_answers_and_sessions_keep_starting() {
    let mut played = in_a_worktree(Homely::new("capped-no-answer"), Some(Level::Enforce));
    let run = last_run(&played);
    let (began, begins) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let placing = played.hubbed.hub.placing.as_mut();
    let placing = placing.expect("the hub places workers");
    placing.grounds = Arc::new(Halts {
        ground: in_worktree(&played.home, &played.asked),
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    });
    let reading = played.hubbed.hub.learns_ahead();
    let reading = reading.expect("the place of the session is to be asked");
    let reading = std::thread::spawn(move || reading.learns());
    begins.recv_timeout(WITHIN).expect("the folder is asked");
    let second = Duration::from_millis(1_000).expect("a duration");
    let sessions = ["t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9"];
    for (n, session) in (1..).zip(sessions) {
        played.session = session;
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": format!("/work/{session}"),
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        let place = if n % 2 == 0 {
            of_project(1)
        } else {
            run.clone()
        };
        let (status, answer) = played.sets_at_once(n, &place, Some(1));
        assert_eq!(status, 202, "{n}: {answer}: {SETTING}");
        // The folder that never answers, and not one that waits behind it.
        assert_eq!(answer["unweighed"], folder_of(&run), "{n}: {SETTING}");
        assert_eq!(were_set(&played), usize::from(n), "{n}: {SETTING}");
        played.clock.advance(second);
    }
    go.send(()).expect("the reading waits");
    reading.join().expect("it ends");
}
