//! A launch into a checkout in which no session was yet (`defined/tried.rs`), held against the same launch once a
//! session started there: over the job of the hub, the files of a home and checkouts on the disk. No harness starts,
//! and no time passes.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use hive_api::contract::launch::LaunchBody;

use super::*;
use crate::daemon::defined::{Tried, Watching};
use crate::daemon::hub::Checkouts as Repositories;
use crate::daemon::hub::testing::ReadsFail;
use crate::daemon::keep::{Busy, Keeper};
use crate::daemon::picture::tests::over;
use crate::daemon::picture::{NotRead, Person, Picture, Reported, Unread};
use crate::daemon::router::Policies;

/// Where the rules are stated.
const RULES: &str =
    "the module docs of crates/hive/src/daemon/defined/tried.rs and placing/laid.rs";

/// A daemon over the files of a home, which goes by the picture of the disk.
struct Daemon {
    hive: Hive,
    watching: Watching,
    picture: Picture,
    checkouts: Arc<Told>,
    left: Arc<Left>,
}

/// The checkouts of the daemon, with what was asked of them.
struct Told {
    of: Arc<dyn Repositories>,
    /// What was done for a launch, in its order: the job of the test adds that it recorded one.
    steps: Arc<Mutex<Vec<&'static str>>>,
    /// Whether the disk gives no answer.
    is_silent: AtomicBool,
}

impl Told {
    /// What was done since this was asked last.
    fn takes(&self) -> Vec<&'static str> {
        std::mem::take(&mut *lock(&self.steps))
    }

    /// The same, where a checkout that was tried anew at once, behind what was read for other runs, was tried once.
    fn does(&self) -> Vec<&'static str> {
        let mut steps = self.takes();
        steps.dedup();
        steps
    }
}

impl Repositories for Told {
    fn below(&self, folder: &Folder) -> Option<Arc<dyn Declarations>> {
        self.of.below(folder)
    }

    fn policies(&self) -> Arc<dyn Policies> {
        self.of.policies()
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        lock(&self.steps).push("taken up");
        self.of.known_below(folder, since)
    }

    fn is_known(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        self.of.is_known(folder, since)
    }

    fn tried(&self, folder: &Reported) -> Result<Option<Tried>, NotRead> {
        lock(&self.steps).push("tried");
        if self.is_silent.load(Ordering::SeqCst) {
            let at = PathBuf::from(folder.folder().as_str());
            return Err(NotRead { at, why: None });
        }
        self.of.tried(folder)
    }
}

/// What looks before a launch, and has the folder that the command left.
#[derive(Default)]
struct Left {
    folder: Mutex<Option<Folder>>,
    asked: AtomicUsize,
}

impl Looks for Left {
    fn looks(&self, workspace: WorkspaceId, _: Option<Tier>, files: Option<OtherFiles>) -> Looked {
        Looked {
            files,
            ..Looked::nothing_in(workspace)
        }
    }

    fn is_of_now(&self, _: &Looked) -> bool {
        true
    }

    fn left(&self, named: WorkspaceId, here: NodeId) -> Option<Folder> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let left = lock(&self.folder).clone();
        left.filter(|folder| folder.workspace(here) == named)
    }
}

/// All that a launch became, but for the folder of the home of the test.
#[derive(PartialEq, Debug)]
struct Became {
    status: u16,
    text: String,
    read: Option<(String, Spends)>,
    /// Whether each launch so far was placed in the folder that this one names.
    places: Vec<bool>,
    launched: usize,
    held: usize,
    kinds: Vec<String>,
}

/// What a session may spend.
type Spends = crate::enforce::launch::Left;

/// The folder of a test, as the system has it.
fn as_it_is(folder: &Path) -> PathBuf {
    let text = Folder::new(folder.display().to_string()).expect("a folder");
    let there = OnDisk.resolve(&text).resolved.expect("the folder stands");
    PathBuf::from(there.as_str())
}

/// `text`, a body of JSON, without the folder `home` of the test. It stands there as the system resolves it or as it was given,
/// which differ where the folder of the temporary files has a short name on Windows or lies behind a link.
fn without_the_home(text: String, home: &Path) -> String {
    // The one that it resolves to may end in the other, so it goes first.
    [as_it_is(home), home.to_owned()]
        .iter()
        .fold(text, |text, home| {
            let home = home.display().to_string();
            text.replace(&home.replace('\\', "\\\\"), "<home>")
        })
}

fn folder_of(path: &Path) -> Folder {
    Folder::new(path.display().to_string()).expect("a folder")
}

impl Daemon {
    /// One over `home`, whose folders `lays` lays out before it starts.
    fn over(home: Homely, lays: impl FnOnce(&Homely, &Path)) -> Self {
        let at = as_it_is(home.home.folder());
        lays(&home, &at);
        Self::of(Hive::over(home, Some(Level::Enforce)))
    }

    /// The daemon of `hive` starts over the files of the home, and has read no checkout.
    fn of(mut hive: Hive) -> Self {
        let facts = &hive.played.hubbed.hub.installation;
        let ids = hive_store::ingest::Home {
            node: facts.node,
            person: facts.person,
            unfiled: project_id(UNFILED),
        };
        let (files, places) = (Arc::new(Disk), Arc::new(OnDisk));
        let mut watching = Watching::load(
            hive.played.home.home.folder(),
            ids,
            Arc::clone(&hive.played.clock) as _,
            Arc::clone(&files) as _,
            Arc::clone(&places) as _,
            None,
        );
        watching.scan();
        let person = Person {
            homes: vec![hive.played.home.home.folder().to_owned()],
            whose: watching.whose(),
        };
        let picture = over((files, places), person, &hive.played.clock);
        let checkouts = Arc::new(Told {
            of: watching.checkouts_by(None, &picture),
            steps: Arc::clone(&hive.steps),
            is_silent: AtomicBool::new(false),
        });
        let left = Arc::new(Left::default());
        let desk = Arc::clone(&hive.played.desk);
        let hub = &mut hive.played.hubbed.hub;
        hub.place_workers(desk, watching.grounds(None));
        hub.watch_checkouts(Arc::clone(&checkouts) as _);
        hub.looked_at_by(Arc::clone(&left) as _);
        Self {
            hive,
            watching,
            picture,
            checkouts,
            left,
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        let at = as_it_is(self.hive.played.home.home.folder());
        name.split('/').fold(at, |at, name| at.join(name))
    }

    /// The first hook of a session in `folder` has its checkouts taken up.
    fn starts_in(&self, folder: &Folder) {
        let of = Reported::by_a_hook(folder.clone());
        let began = self.hive.played.clock.now();
        let is_known = || self.checkouts.is_known(&of, Some(began));
        let within = core::time::Duration::from_mins(1);
        self.picture
            .finds_out(&of, (self.picture.now(), within), is_known);
        let known = self.checkouts.known_below(&of, Some(began));
        known.map(drop).expect("the disk answers");
        self.checkouts.takes();
    }

    /// The command leaves `folder`, and gives the id by which the launch names it.
    fn leaves(&self, folder: &Folder) -> WorkspaceId {
        *lock(&self.left.folder) = Some(folder.clone());
        folder.workspace(self.hive.played.hubbed.hub.installation.node)
    }

    /// The command leaves `folder` and launches there, for the project `project`.
    fn launches_in(&mut self, folder: &Folder, project: u8) -> Became {
        let named = self.leaves(folder);
        self.launches_for(project, Some(named))
    }

    /// A launch for `project` into the folder of the id `workspace`, or into the one that the files say.
    fn launches_for(&mut self, project: u8, workspace: Option<WorkspaceId>) -> Became {
        let hive = &mut self.hive;
        hive.names = json!({ "project": project_id(project), "workspace": workspace });
        let before = hive.played.events().len();
        let (status, text) = hive.launches(None);
        let events = hive.played.events().split_off(before);
        let kind = |event: &Event| {
            let event = serde_json::to_value(event).expect("an event writes");
            event["kind"].as_str().expect("a kind").to_owned()
        };
        let kinds = events.iter().map(kind).collect();
        let read = lock(&hive.read).take();
        // The words of a refusal. Of a launch that is taken it names the place in the log, which is another for each log.
        let text = match status {
            202 => String::new(),
            _ => without_the_home(text, hive.played.home.home.folder()),
        };
        Became {
            status,
            text,
            read,
            places: placed_in(hive)
                .into_iter()
                .map(|one| Some(one) == workspace)
                .collect(),
            launched: hive.launched().len(),
            held: hive.held(),
            kinds,
        }
    }

    /// All that the daemon has of its files and of what holds work, as text.
    fn has(&self) -> String {
        let placing = self.hive.played.hubbed.hub.placing.as_ref();
        let held = format!("{:?}", *lock(&placing.expect("it places work").held));
        let defined = self.watching.defined();
        let files: Vec<_> = (1..7)
            .map(|n| self.folders(n).into_iter().map(|one| one.folder))
            .map(Iterator::collect::<Vec<_>>)
            .collect();
        format!("{held} {:?} {files:?}", defined.world)
    }

    /// Where a launch of `project` may run by the files of the daemon.
    fn folders(&self, project: u8) -> Vec<Place> {
        let placing = self.hive.played.hubbed.hub.placing.as_ref();
        let grounds = &placing.expect("it places work").grounds;
        let here = self.hive.played.hubbed.hub.installation.node;
        grounds.folders(project_id(project), here)
    }
}

/// Lays a checkout at `at/name`, whose project file has `text` behind the id of `project`.
fn checkout(home: &Homely, name: &str, project: u8, text: &str) {
    home.writes(&format!("{name}/.git/HEAD"), "ref: refs/heads/main\n");
    home.writes(
        &format!("{name}/.hive/project.toml"),
        &declares(project, text),
    );
}

/// Makes the folder `tree` a worktree of the checkout `main`, as git lays the two out.
fn worktree(home: &Homely, at: &Path, main: &str, tree: &str) {
    let admin = format!("{main}/.git/worktrees/{tree}");
    let path = |name: &str| at.join(name).display().to_string();
    home.writes(&format!("{main}/.git/HEAD"), "ref: refs/heads/main\n");
    home.writes(&format!("{admin}/commondir"), "../..\n");
    home.writes(
        &format!("{admin}/gitdir"),
        &format!("{}\n", at.join(tree).join(".git").display()),
    );
    home.writes(
        &format!("{tree}/.git"),
        &format!("gitdir: {}\n", path(main) + "/.git/worktrees/" + tree),
    );
}

/// A budget of a day that leaves nothing for a session.
const NOTHING: &str = "[limits]\nbudget_per_day_usd = 0.000001\n";

/// A rule of the first hook: what lies on the disk, where the launch goes and for which project, and what becomes of it.
struct Case {
    rule: &'static str,
    lays: fn(&Homely, &Path),
    /// The folder as the session has it, and as the launch names it, which is where that one leads.
    folder: [&'static str; 2],
    project: u8,
    /// What the refusal says, or `None` where the session is launched.
    says: Option<&'static str>,
    /// Whether the daemon had no folder of the project before.
    is_new: bool,
}

const UNDECLARED: &str = "no project file declares the folder of this launch";
const NOWHERE: &str = "no project file that Hive has read declares a folder of this project";
const BUDGET: &str = "leaves too little for it";
const TWICE: &str = "in one folder of the home or in its repositories, never in both";

/// The checkout `till` of the project 3, whose file has `more` behind its name.
fn till(home: &Homely, more: &str) {
    checkout(home, "till", 3, &format!("name = \"till\"\n{more}"));
}

/// The home lists `folder` for the project 5 below the project `shop`, with `more` in its file.
fn lists(home: &Homely, folder: &Path, more: &str) {
    let listed = format!("[[workspace]]\npath = '{}'\n{more}", folder.display());
    home.writes("projects/shop/site/project.toml", &declares(5, &listed));
}

/// What the file of a checkout of that project says.
const SITE: &str = "name = \"site\"\nparent = \"shop\"\n";

const CASES: &[Case] = &[
    Case {
        rule: "the file of a repository declares its folder",
        lays: |home, _| till(home, ""),
        folder: ["till", "till"],
        project: 3,
        says: None,
        is_new: true,
    },
    Case {
        rule: "it declares a folder below it",
        lays: |home, at| {
            let part = at.join("till").join("part");
            till(
                home,
                &format!("[[workspace]]\npath = '{}'\n", part.display()),
            );
            home.writes("till/part/a", "a");
        },
        folder: ["till/part", "till/part"],
        project: 3,
        says: None,
        is_new: true,
    },
    Case {
        rule: "its own budget holds it",
        lays: |home, _| till(home, NOTHING),
        folder: ["till", "till"],
        project: 3,
        says: Some(BUDGET),
        is_new: true,
    },
    Case {
        rule: "the budget of the parent that it names holds it",
        lays: |home, _| {
            home.limits(NOTHING);
            till(home, "parent = \"shop\"\n");
        },
        folder: ["till", "till"],
        project: 3,
        says: Some(BUDGET),
        is_new: true,
    },
    Case {
        rule: "the budget of the project above it in its repository holds it",
        lays: |home, _| {
            till(home, NOTHING);
            home.writes(
                "till/api/.hive/project.toml",
                &declares(4, "name = \"api\"\nparent = \"till\"\n"),
            );
        },
        folder: ["till/api", "till/api"],
        project: 4,
        says: Some(BUDGET),
        is_new: true,
    },
    Case {
        rule: "the budget of the main checkout holds a worktree whose own file has none",
        lays: |home, at| {
            till(home, NOTHING);
            worktree(home, at, "till", "tree");
            let text = declares(3, "name = \"till\"\n");
            home.writes("tree/.hive/project.toml", &text);
        },
        folder: ["tree", "tree"],
        project: 3,
        says: Some(BUDGET),
        is_new: true,
    },
    Case {
        rule: "a worktree is a folder of its own",
        lays: |home, at| {
            till(home, "");
            worktree(home, at, "till", "tree");
            let text = declares(3, "name = \"till\"\n");
            home.writes("tree/.hive/project.toml", &text);
        },
        folder: ["tree", "tree"],
        project: 3,
        says: None,
        is_new: true,
    },
    Case {
        rule: "a link leads to the checkout",
        lays: |home, at| {
            till(home, "");
            link_to_folder(&at.join("till"), &at.join("link"));
        },
        folder: ["link", "till"],
        project: 3,
        says: None,
        is_new: true,
    },
    Case {
        rule: "a link leads to the checkout, whose budget holds it",
        lays: |home, at| {
            till(home, NOTHING);
            link_to_folder(&at.join("till"), &at.join("link"));
        },
        folder: ["link", "till"],
        project: 3,
        says: Some(BUDGET),
        is_new: true,
    },
    Case {
        rule: "a link in the place of its folder of definition files is not followed",
        lays: |home, at| {
            home.writes("till/.git/HEAD", "ref: refs/heads/main\n");
            home.writes("aside/project.toml", &declares(3, "name = \"till\"\n"));
            link_to_folder(&at.join("aside"), &at.join("till").join(".hive"));
        },
        folder: ["till", "till"],
        project: 3,
        says: Some(NOWHERE),
        is_new: true,
    },
    Case {
        rule: "a project file that does not read declares nothing",
        lays: |home, _| {
            till(home, "");
            home.writes("till/.hive/project.toml", "id = \n");
        },
        folder: ["till", "till"],
        project: 3,
        says: Some(NOWHERE),
        is_new: true,
    },
    Case {
        rule: "a checkout without a project file is none of a project",
        lays: |home, at| {
            home.writes("till/.git/HEAD", "ref: refs/heads/main\n");
            home.writes("work/a", "a");
            lists(home, &at.join("work"), "");
        },
        folder: ["till", "till"],
        project: 5,
        says: Some(UNDECLARED),
        is_new: false,
    },
    Case {
        rule: "the file declares another project than the launch names",
        lays: |home, _| till(home, ""),
        folder: ["till", "till"],
        project: 4,
        says: Some(NOWHERE),
        is_new: true,
    },
    Case {
        // For which of the two projects a session runs there, the part of the sessions asks (`launching/first/tests.rs`).
        rule: "the home lists the folder for another project",
        lays: |home, at| {
            lists(home, &at.join("till"), "");
            till(home, "");
        },
        folder: ["till", "till"],
        project: 3,
        says: None,
        is_new: true,
    },
    Case {
        rule: "the home lists the folder for another project, and the budget of the one that the file declares holds it",
        lays: |home, at| {
            lists(home, &at.join("till"), "");
            till(home, NOTHING);
        },
        folder: ["till", "till"],
        project: 5,
        says: Some(BUDGET),
        is_new: false,
    },
    Case {
        rule: "the home lists the folder for another project, whose own budget holds it",
        lays: |home, at| {
            lists(home, &at.join("till"), NOTHING);
            till(home, "");
        },
        folder: ["till", "till"],
        project: 5,
        says: Some(BUDGET),
        is_new: false,
    },
    Case {
        rule: "the home lists the folder for the project that the file declares as well",
        lays: |home, at| {
            lists(home, &at.join("till"), "");
            checkout(home, "till", 5, SITE);
        },
        folder: ["till", "till"],
        project: 5,
        says: Some(TWICE),
        is_new: false,
    },
    Case {
        rule: "the home has the project that the file declares in another folder",
        lays: |home, at| {
            home.writes("work/a", "a");
            lists(home, &at.join("work"), "");
            checkout(home, "till", 5, SITE);
        },
        folder: ["till", "till"],
        project: 5,
        says: Some(TWICE),
        is_new: false,
    },
];

/// Each rule by which the first hook of a session takes a checkout up holds a launch that comes before any session.
/// The launch is asked both ways, in two homes with the same files: before a session was in the folder, and after the
/// first hook of one. It gets the same answer, the same words of what it is not held to, the same money and the same
/// events. Where it is refused, the daemon has nothing of the checkout. Where it is launched, it has it as after the
/// hook.
#[test]
fn a_launch_is_placed_as_it_would_be_after_the_first_hook_of_a_session_there() {
    for case in CASES {
        let rule = format!("{}: {RULES}", case.rule);
        let [mut first, mut after] =
            ["launch-first", "launch-after"].map(|name| Daemon::over(Homely::new(name), case.lays));
        let [hook, named] = case.folder;
        let folder = folder_of(&first.at(named));
        let before = first.has();
        let is_new = first.folders(case.project).is_empty();
        assert_eq!(is_new, case.is_new, "the premise: {rule}");
        let own = first.launches_in(&folder, case.project);
        let had = first.has();

        after.starts_in(&folder_of(&after.at(hook)));
        let folder = folder_of(&after.at(named));
        let expected = after.launches_in(&folder, case.project);

        assert_eq!(own, expected, "{rule}");
        match case.says {
            None => assert_eq!((own.status, own.launched), (202, 1), "{rule}: {}", own.text),
            Some(says) => {
                assert_eq!((own.status, own.launched), (422, 0), "{rule}: {}", own.text);
                assert!(own.text.contains(says), "{rule}: {}", own.text);
                assert_eq!(had, before, "{rule}: a refusal leaves nothing");
            }
        }
        if case.says.is_none() {
            let folders = [&first, &after].map(|daemon| daemon.folders(case.project).len());
            assert_eq!(folders[0], folders[1], "{rule}: it is taken up");
            assert!(folders[0] > 0, "{rule}");
        }
    }
}

/// The daemon tries the checkout before the job, and takes it up once the log has the launch, before the person reads
/// that it stands. From then on a launch needs no text of the folder, and none that names it.
#[test]
fn a_checkout_is_taken_up_once_the_log_has_the_launch() {
    let mut daemon = Daemon::over(Homely::new("launch-order"), |home, _| till(home, ""));
    let folder = folder_of(&daemon.at("till"));
    let nowhere = daemon.launches_for(3, None);
    assert_eq!(nowhere.status, 422, "{RULES}: {}", nowhere.text);
    assert!(nowhere.text.contains(NOWHERE), "{RULES}: {}", nowhere.text);
    let says = "once hive steer launch started a session there";
    assert!(nowhere.text.contains(says), "{RULES}: {}", nowhere.text);
    assert_eq!(
        daemon.checkouts.takes(),
        [""; 0],
        "no folder is named: {RULES}"
    );

    let launched = daemon.launches_in(&folder, 3);
    assert_eq!(launched.status, 202, "{RULES}: {}", launched.text);
    let steps = daemon.checkouts.does();
    assert_eq!(steps, ["tried", "recorded", "taken up"], "{RULES}");
    assert_eq!(daemon.folders(3).len(), 1, "{RULES}");

    *lock(&daemon.left.folder) = None;
    let asked = daemon.left.asked.load(Ordering::SeqCst);
    let here = daemon.hive.played.hubbed.hub.installation.node;
    for named in [None, Some(folder.workspace(here))] {
        let launched = daemon.launches_for(3, named);
        assert_eq!(launched.status, 202, "{RULES}: {}", launched.text);
        let steps = daemon.checkouts.does();
        assert_eq!(steps, ["tried", "recorded"], "nothing is new: {RULES}");
    }
    let again = daemon.left.asked.load(Ordering::SeqCst);
    assert_eq!(again, asked, "a file declares it: {RULES}");
}

/// What refuses a launch behind its place, as the no of the person to what the folder brings does, leaves nothing of
/// the checkout with the daemon, and so does a log that did not keep the launch. The next launch there is tried anew.
#[test]
fn a_launch_that_is_not_in_the_log_leaves_no_checkout() {
    let mut daemon = Daemon::over(Homely::new("launch-undone"), |home, _| {
        till(home, "parent = \"shop\"\n");
    });
    let folder = folder_of(&daemon.at("till"));
    let before = daemon.has();
    for (why, status) in [("refused", 422), ("steer", 422), ("not appended", 500)] {
        match why {
            "refused" => *lock(&daemon.hive.later) = Some("the person said no"),
            "steer" => daemon.hive.turns_off_in_the_job(),
            _ => daemon.hive.played.appends_fail.store(1, Ordering::SeqCst),
        }
        let refused = daemon.launches_in(&folder, 3);
        assert!(refused.status >= status, "{why}: {RULES}: {}", refused.text);
        let by_steer = refused.text.contains("Steer was turned off");
        assert_eq!(by_steer, why == "steer", "{RULES}: {}", refused.text);
        daemon.hive.played.hubbed.hub.steers();
        assert!(!daemon.checkouts.takes().contains(&"taken up"), "{RULES}");
        assert_eq!(daemon.has(), before, "{RULES}");
        *lock(&daemon.hive.later) = None;
    }
    let launched = daemon.launches_in(&folder, 3);
    assert_eq!(launched.status, 202, "{RULES}: {}", launched.text);
    assert_eq!(daemon.folders(3).len(), 1, "{RULES}");
}

/// A keeper whose groups do not commit while `cuts` says so: a job runs on a copy of the store, which goes.
#[derive(Clone)]
struct Cuts {
    store: Arc<Mutex<ReadsFail>>,
    cuts: Arc<AtomicBool>,
}

impl Keeper for Cuts {
    type Writer = ReadsFail;

    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut ReadsFail) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        // The thread of a keeper has nothing as its job begins.
        let mut store = (self.store.lock()).unwrap_or_else(PoisonError::into_inner);
        if self.cuts.load(Ordering::SeqCst) {
            let mut copy = ReadsFail {
                store: store.store.copy(),
                fails: Arc::clone(&store.fails),
                appends_fail: Arc::clone(&store.appends_fail),
                rows: hive_store::log::fold::MemoryFolds::default(),
            };
            let _ = job(&mut copy);
            done(Err(StoreError::new("the group of the job did not commit")));
        } else {
            done(job(&mut store));
        }
        Ok(())
    }

    fn own_view(writer: &ReadsFail, read: &mut dyn FnMut(&dyn Reader)) {
        read(&writer.reader());
    }
}

/// The job recorded the launch, and what its group wrote did not commit. So the log may not have the launch, and
/// nothing is taken up.
#[test]
fn a_launch_whose_group_did_not_commit_leaves_no_checkout() {
    let mut daemon = Daemon::over(Homely::new("launch-cut"), |home, _| till(home, ""));
    let cuts = Arc::new(AtomicBool::new(true));
    let of = Arc::clone(&cuts);
    let hub = &mut daemon.hive.played.hubbed.hub;
    let handed = hub.hand_over(|store| {
        let store = Arc::new(Mutex::new(store));
        Ok((Cuts { store, cuts: of }, ()))
    });
    handed.expect("the keeper of the test takes the store");
    let folder = folder_of(&daemon.at("till"));
    let failed = daemon.launches_in(&folder, 3);
    assert!(failed.status >= 500, "{RULES}: {}", failed.text);
    assert_eq!(daemon.checkouts.does(), ["tried", "recorded"], "{RULES}");
    assert!(daemon.folders(3).is_empty(), "{RULES}");
    cuts.store(false, Ordering::SeqCst);
    let launched = daemon.launches_in(&folder, 3);
    assert_eq!(launched.status, 202, "{RULES}: {}", launched.text);
    let steps = daemon.checkouts.does();
    assert_eq!(steps, ["tried", "recorded", "taken up"], "{RULES}");
}

/// A part that launches brings its checkout as a command does (`served.rs`, A part that decides): once the log has the
/// launch. Where its group did not commit nothing is taken up, and neither where the job went by the reading, or had a
/// place by it, and recorded something that is no start of its session, as that of another one, nor where it recorded one
/// and refused behind it. A session that goes on brings its checkout as one that is launched does. A job that names
/// another reading once it has its place brings the checkout of the one by which it was placed.
#[test]
fn a_part_brings_a_checkout_by_a_launch_that_the_log_has_and_by_nothing_else() {
    for (what, is_launched, cut) in [
        ("launched", true, false),
        ("not kept", true, true),
        ("no launch", false, false),
        ("placed", false, false),
        ("placed, with a start of before", false, false),
        ("placed, and another session starts", false, false),
        ("placed, and the session goes on", false, false),
        ("placed, started and refused", false, false),
        ("placed by one reading and then by another", true, false),
    ] {
        let mut daemon = Daemon::over(Homely::new("launch-part"), |home, _| {
            till(home, "");
            checkout(home, "other", 4, "name = \"other\"\n");
        });
        let cuts = Arc::new(AtomicBool::new(cut));
        let hub = &mut daemon.hive.played.hubbed.hub;
        let handed = hub.hand_over(|store| {
            let store = Arc::new(Mutex::new(store));
            Ok((Cuts { store, cuts }, ()))
        });
        handed.expect("the keeper of the test takes the store");
        let [laid, other_laid] = [("till", 3), ("other", 4)].map(|(name, project)| {
            let folder = folder_of(&daemon.at(name));
            let mut body = LaunchBody::new(project_id(project), "go".to_owned());
            body.workspace = Some(daemon.leaves(&folder));
            let hub = &mut daemon.hive.played.hubbed.hub;
            let laid = read_here(hub.reads_for_launch(&body).expect("the hub has a router"));
            assert!(laid.tried().is_some(), "the premise: {name}");
            laid
        });
        let hub = &mut daemon.hive.played.hubbed.hub;
        let asked = |run: u8| ToPlace {
            project: project_id(3),
            role: None,
            tier: None,
            node: hub.installation.node,
            run: run_id(run),
            opens: true,
            cap: None,
            knows: None,
            agent: agent_id(run),
            session: session_id(run),
        };
        let (launch, other) = (asked(101), asked(102));
        let actor = Actor::Person {
            person: PersonId::new(at(0), [7; RANDOM_BYTES]),
        };
        let job = move |deciding: &mut dyn Deciding| {
            deciding.goes_by(laid);
            if is_launched {
                let became = deciding.places(&launch)?;
                if what.ends_with("another") {
                    deciding.goes_by(other_laid);
                }
                return written(deciding, became, (&launch, &actor), None);
            }
            if what.ends_with("before") {
                let launched = session::Launched {
                    rotation: None,
                    carry: None,
                    continues: None,
                };
                let of_it = (Some(launch.agent), Some(launch.session));
                let launched = event_of(&launch, 3, of_it, launched.into());
                let text = serde_json::to_string(&launched).expect("an event writes");
                deciding.writer().append(vec![text])?;
            }
            if what.starts_with("placed") {
                assert!(deciding.places(&launch)?.placed.is_ok(), "the premise");
            }
            let started = agent::Started {
                parent: None,
                step: None,
                template: None,
                name: "another".parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            };
            let launched = session::Launched {
                rotation: None,
                carry: None,
                continues: None,
            };
            let resumed = session::Resumed {
                rotation: None,
                placement: None,
            };
            let (of, in_it, data) = match what {
                "placed, and another session starts" => (&other, true, launched.into()),
                "placed, and the session goes on" => (&launch, true, resumed.into()),
                "placed, started and refused" => (&launch, true, launched.into()),
                _ => (&other, false, started.into()),
            };
            let of_it = (Some(of.agent), in_it.then_some(of.session));
            let another = event_of(of, 4, of_it, data);
            let text = serde_json::to_string(&another).expect("an event writes");
            let appended = deciding.writer().append(vec![text])?;
            let Some(Appended::New(place)) = appended.first() else {
                panic!("the store keeps an event: {appended:?}");
            };
            if what.ends_with("refused") {
                return Ok(Done::Refused(refusal("It is refused all the same.")));
            }
            Ok(Done::Recorded {
                event: another.id,
                at: *place,
            })
        };
        let waiting = hub.decide(Box::new(job));
        let waiting = waiting.unwrap_or_else(|_| panic!("the writer takes the job"));
        let decided = hub.decided(waiting.kept_now());
        let is_recorded = matches!(decided, Ok(Done::Recorded { .. }));
        assert_eq!(
            is_recorded,
            !cut && !what.ends_with("refused"),
            "{what}: {RULES}"
        );
        let is_taken_up = daemon.checkouts.takes().contains(&"taken up");
        let starts = is_launched || what.ends_with("goes on");
        assert_eq!(is_taken_up, starts && !cut, "{what}: {RULES}");
        let folders = [3, 4].map(|project| daemon.folders(project).len());
        assert_eq!(folders, [usize::from(is_taken_up), 0], "{what}: {RULES}");
    }
}

/// A file names a folder that is not there, or one that nobody may ask for on its word. The look before a launch does
/// not ask for it either.
#[test]
fn a_folder_that_does_not_resolve_is_not_looked_at_for_a_launch() {
    let mut daemon = Daemon::over(Homely::new("launch-gone"), |home, at| {
        lists(home, &at.join("gone"), "");
    });
    let places = daemon.folders(5);
    let [place] = places.as_slice() else {
        panic!("the file names one folder: {places:?}");
    };
    assert!(!place.resolved, "the premise: {RULES}");
    for named in [None, Some(place.workspace)] {
        let refused = daemon.launches_for(5, named);
        assert_eq!(refused.status, 422, "{RULES}: {}", refused.text);
        assert_eq!(daemon.checkouts.takes(), [""; 0], "{RULES}");
    }
}

/// Both launches are read before the job of either, and the budget of the checkout leaves the price of one session.
/// The first is recorded, and the second reads what is held for it, as it does in a checkout that the daemon had.
#[test]
fn of_two_launches_at_once_into_a_checkout_the_second_is_held_by_the_budget_of_the_first() {
    let home = Homely::new("launch-both");
    let cap = home.price("sonnet") + 1;
    let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
    let limits = format!("[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n");
    let mut daemon = Daemon::over(home, |home, _| {
        till(home, &limits);
        checkout(home, "other", 4, "name = \"other\"\n");
    });
    let reads = |daemon: &mut Daemon, name: &str, project: u8| {
        let named = daemon.leaves(&folder_of(&daemon.at(name)));
        let names = json!({ "project": project_id(project), "workspace": named });
        daemon.hive.names = names.clone();
        (names, daemon.hive.reads())
    };
    let laid = [("till", 3), ("till", 3), ("other", 4)].map(|(name, project)| {
        let (names, laid) = reads(&mut daemon, name, project);
        assert!(laid.tried().is_some(), "{name}: {RULES}");
        (names, laid)
    });
    let mut became = Vec::new();
    for (n, (names, laid)) in (1..).zip(laid) {
        daemon.hive.names = names;
        became.push(daemon.hive.sends(n, None, Some(laid)));
    }
    let statuses: Vec<u16> = became.iter().map(|(status, _)| *status).collect();
    assert_eq!(statuses, [202, 422, 202], "{RULES}: {became:?}");
    assert!(became[1].1.contains(HELD), "{RULES}: {}", became[1].1);
    for project in [3, 4] {
        assert_eq!(daemon.folders(project).len(), 1, "{project}: {RULES}");
    }
}

/// A command that is sent again is answered by what became of it, and takes nothing up a second time.
#[test]
fn a_launch_that_is_sent_again_takes_nothing_up_again() {
    let mut daemon = Daemon::over(Homely::new("launch-again"), |home, _| till(home, ""));
    let named = daemon.leaves(&folder_of(&daemon.at("till")));
    daemon.hive.names = json!({ "project": project_id(3), "workspace": named });
    let laid = [(); 2].map(|()| daemon.hive.reads());
    assert_eq!(daemon.checkouts.does(), ["tried"], "{RULES}");
    let answers = laid.map(|laid| daemon.hive.sends(9, None, Some(laid)));
    assert_eq!(answers[0].0, 202, "{RULES}: {}", answers[0].1);
    assert_eq!(answers[0], answers[1], "{RULES}");
    assert_eq!(
        daemon.checkouts.takes(),
        ["recorded", "taken up"],
        "{RULES}"
    );
    assert_eq!(daemon.hive.launched().len(), 1, "{RULES}");
}

/// A session was in the folder once, by a link or by its own name, and the daemon started anew since and has read
/// none of its checkouts. The log says how the folder is written, so a launch needs no text of it.
#[test]
fn a_folder_of_the_log_is_launched_in_with_no_text_of_it() {
    for name in ["link", "till"] {
        is_launched_in_by_the_log(name);
    }
}

fn is_launched_in_by_the_log(name: &str) {
    let home = Homely::new("launch-of-the-log");
    let at = as_it_is(home.home.folder());
    till(&home, "");
    link_to_folder(&at.join("till"), &at.join("link"));
    let mut hive = Hive::over(home, Some(Level::Enforce));
    let started = hive.meets("s5", &at.join(name));
    let Data::SessionStarted(session) = &started.data else {
        panic!("the start of a session: {:?}", started.data);
    };
    let through = session.workspace;
    let mut daemon = Daemon::of(hive);
    assert!(daemon.folders(3).is_empty(), "the premise: {RULES}");
    *lock(&daemon.hive.later) = Some("the person said no");
    let refused = daemon.launches_for(3, Some(through));
    assert_eq!(refused.status, 422, "{RULES}: {}", refused.text);
    // The session was there, whatever becomes of the launch, and its place is read for the budgets.
    assert_eq!(daemon.folders(3).len(), 1, "{RULES}");
    *lock(&daemon.hive.later) = None;
    let launched = daemon.launches_for(3, Some(through));
    assert_eq!(launched.status, 202, "{RULES}: {}", launched.text);
    let here = daemon.hive.played.hubbed.hub.installation.node;
    let there = folder_of(&daemon.at("till")).workspace(here);
    assert_eq!(there == through, name == "till", "the premise: {RULES}");
    assert_eq!(placed_in(&daemon.hive), [there], "{RULES}");
}

/// The disk does not say in time what holds the folder. The launch is refused, says that it may be sent again, and
/// leaves nothing.
#[test]
fn a_launch_into_a_checkout_of_a_disk_that_does_not_answer_waits() {
    let mut daemon = Daemon::over(Homely::new("launch-silent"), |home, _| till(home, ""));
    let folder = folder_of(&daemon.at("till"));
    let before = daemon.has();
    daemon.checkouts.is_silent.store(true, Ordering::SeqCst);
    let refused = daemon.launches_in(&folder, 3);
    let says = "were not read in time";
    let is_late = refused.status == 422 && refused.text.contains(says);
    assert!(is_late, "{RULES}: {} {}", refused.status, refused.text);
    assert_eq!(daemon.has(), before, "{RULES}");
    daemon.checkouts.is_silent.store(false, Ordering::SeqCst);
    let launched = daemon.launches_in(&folder, 3);
    assert_eq!(launched.status, 202, "{RULES}: {}", launched.text);
}

/// A session ran in another checkout, which the daemon has not read since its start, and a budget has it read for the
/// launch. The files of the launch are made anew behind that, and have both.
#[test]
fn the_files_of_a_launch_have_the_checkouts_that_were_read_for_it() {
    let home = Homely::new("launch-beside");
    let at = as_it_is(home.home.folder());
    till(&home, "");
    checkout(&home, "aside", 4, "name = \"aside\"\n");
    let mut hive = Hive::over(home, Some(Level::Enforce));
    hive.meets("s5", &at.join("aside"));
    let mut daemon = Daemon::of(hive);
    let named = daemon.leaves(&folder_of(&daemon.at("till")));
    daemon.hive.names = json!({ "project": project_id(3), "workspace": named });
    let laid = daemon.hive.reads();
    assert_eq!(daemon.checkouts.takes(), ["tried", "tried"], "{RULES}");
    let Laid::Read { files, .. } = &laid else {
        panic!("the files of the checkout read");
    };
    let looked = files
        .looked
        .as_ref()
        .and_then(|looked| looked.files.as_ref());
    let looked = looked.expect("it looked by the files of the launch");
    let is_one = Arc::ptr_eq(&looked.snapshot, &files.stands.snapshot);
    assert!(is_one, "it looked by those that hold the launch: {RULES}");
    let here = daemon.hive.played.hubbed.hub.installation.node;
    let tried = laid.tried().expect("a checkout that is new").grounds();
    for project in [3, 4] {
        let folders = tried.folders(project_id(project), here);
        assert_eq!(folders.len(), 1, "{project}: {RULES}");
    }
    let had = [3, 4].map(|project| daemon.folders(project).len());
    assert_eq!(
        had,
        [0, 1],
        "the one of the session is the daemon's: {RULES}"
    );
    let (status, text) = daemon.hive.sends(1, None, Some(laid));
    assert_eq!(status, 202, "{RULES}: {text}");
    assert_eq!(daemon.folders(3).len(), 1, "{RULES}");
}
