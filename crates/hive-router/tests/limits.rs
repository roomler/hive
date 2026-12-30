//! What the files of a project say holds a launch, from the file itself to the answer of the
//! enforcement: one that reads, one that broke after it had read, whose last definition holds, and
//! one that never read, which is never taken for a project that every account may serve. So do the
//! files of each checkout of the project, and the folders of the projects that the person keeps.
//!
//! The tests stand outside the crate since they need the keeper of the snapshots, which no source
//! file of the router names (`tests/pure.rs`).

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_adapter::{AdapterLevel, Declaration, IdScope};
use hive_core::account::{Account, AccountFields, AccountKind};
use hive_core::cost::Money;
use hive_core::id::{
    AccountId, AgentId, NodeId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields, Tier};
use hive_core::time::Timestamp;
use hive_registry::file::{FilePath, Files, Item, Memory, Root, Stamp, Standing};
use hive_registry::kinds::every;
use hive_registry::registry::{Origin, Registry, Snapshot};
use hive_router::budget::{Held, Place, Spending, Spent, Unpriced, Work};
use hive_router::contract::{
    AccountState, Dial, For, Headroom, NodeState, Policy, Request, Router, Share, State,
};
use hive_router::enforce::accounts::Line;
use hive_router::enforce::files::{
    Limited, Unread, limited, not_loaded, of_cap, of_days, of_list, of_run, steps,
};
use hive_router::enforce::{Limits, OfLists, Refused, place};
use hive_router::rules::Rules;
use hive_store::projections::cost::day::{Day, Zone};

/// The project at the top and the one below it.
const TOP: &str = "019b0000-0000-7000-8000-000000000011";
const BELOW: &str = "019b0000-0000-7000-8000-000000000012";
/// One that stands between the two where a test puts it there.
const MIDDLE: &str = "019b0000-0000-7000-8000-000000000013";
/// One that no file declares.
const NOWHERE: &str = "019b0000-0000-7000-8000-000000000014";

/// How a name that is not UTF-8 is shown.
const UNNAMED: &str = "acm\u{fffd}";

/// The files as they read, and the same two broken: a list that names an account, which no file of
/// a repository may, and a file that is no TOML.
const TOP_READS: &str =
    "name = \"top\"\n[limits]\nbudget_per_run_usd = 40\naccounts = [\"tag:own\"]\n";
const TOP_BROKEN: &str = "name = \"top\"\n[limits]\naccounts = [\"own\"]\n";
const BELOW_READS: &str = "name = \"below\"\nparent = \"top\"\n[limits]\nbudget_per_run_usd = 10\n";
const BELOW_BROKEN: &str = "name = \n";

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_797_895_800_000 + seconds * 1_000).expect("a time")
}

fn id(text: &str) -> ProjectId {
    text.parse().expect("an id")
}

fn root(folder: &str) -> PathBuf {
    Path::new("work").join(folder)
}

fn write(files: &Memory, folder: &str, project: &str, text: &str) {
    let path = root(folder).join(".hive").join("project.toml");
    files.write(&path, format!("id = \"{project}\"\n{text}").as_bytes());
}

/// What a daemon that starts at a time loads of the two repositories.
fn start(files: &dyn Files, seconds: i64) -> Registry {
    let mut registry = Registry::new(every(), Path::new("home"));
    registry.load(files, at(seconds));
    for folder in ["top", "below"] {
        registry.add_repository(&root(folder), files);
    }
    registry
}

/// The limits of the project below, for work that names its checkout or none.
fn line(snapshot: &Snapshot, own: bool) -> Result<Vec<Limited>, Vec<String>> {
    let own = own.then(|| Origin::Root(Root::Repository(root("below"))));
    limited(snapshot, id(BELOW), own.as_ref())
        .map_err(|unread| unread.problems.into_iter().map(|one| one.file).collect())
}

/// Files of which one folder stands and cannot be listed.
struct Unlisted<'a>(&'a Memory, PathBuf);

/// Files of which one folder holds a folder whose name is not UTF-8.
struct Unnamed<'a>(&'a Memory, PathBuf);

impl Files for Unlisted<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        if folder == self.1 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        self.0.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.0.standing(path)
    }
}

impl Files for Unnamed<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let mut items = self.0.items(folder)?;
        if folder == self.1 {
            items.push(Item {
                name: UNNAMED.to_owned(),
                lossy: true,
                link: false,
                folder: true,
                stamp: None,
            });
        }
        Ok(items)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.0.standing(path)
    }
}

/// What the run of the work and each project on the day have spent, and nothing held.
#[derive(Clone, Copy)]
struct Spends(Spent);

impl Spends {
    /// So many dollars.
    fn dollars(text: &str) -> Self {
        let money = Money::from_dollars(text).expect("an amount");
        Self(Spent {
            money,
            ..Spent::NONE
        })
    }
}

impl Spending for Spends {
    fn run(&self, _: RunId) -> Spent {
        self.0
    }

    fn project(&self, _: ProjectId, _: Day) -> Spent {
        self.0
    }

    fn account(&self, _: AccountId, _: Day) -> Spent {
        Spent::NONE
    }

    fn held(&self, _: Place, _: Timestamp) -> Option<Held> {
        None
    }

    fn unpriced(&self, _: Place, _: Option<Day>) -> Vec<Unpriced> {
        Vec::new()
    }
}

/// What a launch of the project below gets by the files of a snapshot, where the person's order is
/// `client`, then `own`: the account that it is placed on, or the files that do not read.
fn launch(snapshot: &Snapshot) -> Result<&'static str, Vec<String>> {
    match asked(snapshot, For::Launch) {
        Ok((account, lists)) => {
            assert_eq!(lists, OfLists::Asked);
            Ok(account)
        }
        Err(Refused::Unread { problems }) => {
            assert!(!problems.is_empty(), "a refusal names a file");
            Err(problems.into_iter().map(|one| one.file).collect())
        }
        Err(other) => panic!("another refusal: {other:?}"),
    }
}

fn harness() -> HarnessName {
    "claude-code".parse().expect("a harness")
}

fn node() -> NodeId {
    NodeId::new(at(0), [3; RANDOM_BYTES])
}

fn workspace() -> WorkspaceId {
    WorkspaceId::new(at(0), [4; RANDOM_BYTES])
}

/// The two accounts of the person's order.
fn accounts() -> [(&'static str, AccountId); 2] {
    [("client", 1), ("own", 2)]
        .map(|(name, seed)| (name, AccountId::new(at(0), [seed; RANDOM_BYTES])))
}

/// The same as the person's list holds them, each with its name as its tag.
fn listed() -> [Account; 2] {
    accounts().map(|(name, id)| {
        Account::new(AccountFields {
            id,
            name: name.parse().expect("a name"),
            provider: "anthropic".parse().expect("a provider"),
            kind: AccountKind::Api,
            fingerprint: None,
            tags: vec![name.parse().expect("a tag")],
        })
        .expect("an account")
    })
}

/// The account that a session runs on.
fn account_of(placement: &Placement) -> Option<AccountRef> {
    let PlacementFields::Observed { account, .. } = &**placement else {
        panic!("a session that was found");
    };
    account.clone()
}

/// What a worker gets whose session runs on an account.
fn worker(snapshot: &Snapshot, on: &str) -> Result<(&'static str, OfLists), Refused> {
    let placement = running(on);
    let parent = AgentId::new(at(0), [6; RANDOM_BYTES]);
    asked(snapshot, For::Worker { parent, placement })
}

/// The placement of a session that runs on an account.
fn running(on: &str) -> Placement {
    let on = accounts().into_iter().find(|(name, _)| *name == on);
    let account = on.expect("an account of the order").1;
    let placement = Placement::new(PlacementFields::Observed {
        harness: harness(),
        node: node(),
        workspace: workspace(),
        model: None,
        effort: None,
        account: Some(AccountRef::Listed { account }),
    });
    placement.expect("a placement")
}

/// The account that a piece of work of the project below is placed on by the files of a snapshot,
/// where nothing is spent, and whether the lists could be asked.
fn asked(snapshot: &Snapshot, for_: For) -> Result<(&'static str, OfLists), Refused> {
    let read = limited(snapshot, id(BELOW), None);
    weighed(&read, for_, Spends(Spent::NONE))
}

/// The same by what was read of the files, beside what was spent.
fn weighed(
    read: &Result<Vec<Limited>, Unread>,
    for_: For,
    spends: Spends,
) -> Result<(&'static str, OfLists), Refused> {
    let (harness, node, workspace) = (harness(), node(), workspace());
    let (named, accounts) = (accounts(), listed());
    let order = named.map(|(_, id)| {
        let some_left = Headroom::Left(Share::new(50).expect("a share"));
        let mut state = AccountState::new(id, some_left);
        state.profiles.push((node, harness.clone()));
        state
    });
    let mut one = NodeState::new(node);
    one.harnesses.push(harness.clone());
    one.workspaces.push(workspace);
    let nodes = [one];
    let levels = BTreeSet::from([AdapterLevel::Exec]);
    let harnesses = [Declaration::new(harness.clone(), levels, IdScope::Node)];
    let model = DialSetting::try_from("standard-1".to_owned()).expect("a model");
    let dial = Dial::new(harness.clone(), Tier::Standard, model, None, 15);
    let mut policy = Policy::new(Tier::Standard, vec![dial]);
    policy.harness = Some(harness);
    let mut request = Request::new(for_, id(BELOW));
    request.workspaces.push(workspace);
    let known = known(read);
    let line = steps(known);
    let run = RunId::new(at(0), [5; RANDOM_BYTES]);
    let budgets = [of_run(known, run), of_days(known)].concat();
    let placed = place(
        &Rules::new(policy),
        &request,
        &State::new(at(0), &harnesses, &order, &nodes),
        &Work {
            runs: &[run],
            runs_whole: true,
            projects: &[id(BELOW), id(MIDDLE), id(TOP)],
            accounts: &[],
            at: at(0),
        },
        &Limits {
            pins: &[],
            line: match read {
                Ok(_) => Line::Read(&line),
                Err(unread) => Line::Unread {
                    steps: &line,
                    problems: &unread.problems,
                },
            },
            accounts: &accounts,
            budgets: &budgets,
            zone: &Zone::utc(),
            spending: &spends,
            price: &|_| 15,
        },
    );
    placed.map(|placed| {
        let on = placed.decision.chosen().account.clone();
        let is = |id| on == Some(AccountRef::Listed { account: id });
        let of = named.into_iter().find(|(_, id)| is(*id));
        (of.expect("an account of the order").0, placed.lists)
    })
}

/// What is known of the line of the project below, whether all of it is or not.
fn known(read: &Result<Vec<Limited>, Unread>) -> &[Limited] {
    match read {
        Ok(line) => line,
        Err(unread) => &unread.line,
    }
}

/// The path of a project's file, as a problem names it.
fn file(folder: &str) -> String {
    let path = root(folder).join(".hive").join("project.toml");
    path.display().to_string()
}

#[test]
fn a_file_that_broke_after_it_had_read_holds_by_what_it_last_said() {
    let files = Memory::new();
    write(&files, "top", TOP, TOP_READS);
    write(&files, "below", BELOW, BELOW_READS);
    let mut registry = start(&files, 0);
    let before = line(&registry.current(), false).expect("both files read");
    assert_eq!(before.len(), 2);
    assert_eq!(launch(&registry.current()), Ok("own"));
    write(&files, "top", TOP, TOP_BROKEN);
    write(&files, "below", BELOW, BELOW_BROKEN);
    assert!(registry.scan(&files, at(60)).is_some(), "problems came");
    let after: Arc<Snapshot> = registry.current();
    assert!(!after.problems().is_empty(), "both files are broken");
    for own in [false, true] {
        assert_eq!(line(&after, own).as_ref(), Ok(&before), "{own}");
    }
    assert_eq!(launch(&after), Ok("own"));
}

#[test]
fn a_file_that_never_read_refuses_the_launch_and_is_named() {
    let files = Memory::new();
    let broken = |top: bool, below: bool| {
        write(&files, "top", TOP, if top { TOP_BROKEN } else { TOP_READS });
        let text = if below { BELOW_BROKEN } else { BELOW_READS };
        write(&files, "below", BELOW, text);
        launch(&start(&files, 0).current())
    };
    assert_eq!(broken(false, false), Ok("own"));
    // Its own file, the one above it, and both. A project whose parent no file declares is no part
    // of the tree, which its own file is told for.
    assert_eq!(broken(false, true), Err(vec![file("below")]));
    assert_eq!(broken(true, false), Err(vec![file("below"), file("top")]));
    assert_eq!(broken(true, true), Err(vec![file("below"), file("top")]));
    // Mended, the same work is asked for again.
    assert_eq!(broken(false, false), Ok("own"));
}

#[test]
fn a_folder_of_definitions_that_cannot_be_listed_refuses_the_launch_and_is_named() {
    let files = Memory::new();
    write(&files, "top", TOP, TOP_READS);
    write(&files, "below", BELOW, BELOW_READS);
    let folder = root("below").join(".hive");
    let named = folder.display().to_string();
    let unlisted = Unlisted(&files, folder);
    let snapshot = start(&unlisted, 0).current();
    assert_eq!(launch(&snapshot), Err(vec![named.clone()]));
    assert_eq!(line(&snapshot, true), Err(vec![named]));
}

#[test]
fn a_worker_is_held_to_the_list_that_reads_below_a_file_that_does_not() {
    let files = Memory::new();
    write(&files, "top", TOP, TOP_BROKEN);
    let listed = format!("{BELOW_READS}accounts = [\"tag:client\"]\n");
    write(&files, "below", BELOW, &listed);
    let snapshot = start(&files, 0).current();
    assert_eq!(worker(&snapshot, "client"), Ok(("client", OfLists::Unread)));
    let refused = worker(&snapshot, "own");
    assert!(
        matches!(refused, Err(Refused::NoAccount { parent: Some(_) })),
        "{refused:?}"
    );
    // With no list of its own nothing that reads rules an account out.
    write(&files, "below", BELOW, BELOW_READS);
    let snapshot = start(&files, 0).current();
    for on in ["client", "own"] {
        assert_eq!(worker(&snapshot, on), Ok((on, OfLists::Unread)));
    }
    // The list above rules `client` out as soon as its file reads.
    write(&files, "top", TOP, TOP_READS);
    let snapshot = start(&files, 0).current();
    assert_eq!(worker(&snapshot, "own"), Ok(("own", OfLists::Asked)));
    let refused = worker(&snapshot, "client");
    assert!(
        matches!(refused, Err(Refused::NoAccount { parent: Some(_) })),
        "{refused:?}"
    );
}

/// Writes the file of a project that the person keeps in the home.
fn keep(files: &Memory, folder: &str, project: &str, text: &str) {
    let folder = Path::new("home/projects").join(folder);
    let text = format!("id = \"{project}\"\n{text}");
    files.write(&folder.join("project.toml"), text.as_bytes());
}

/// A registry over the home and some repositories.
fn registry(files: &dyn Files, repositories: &[&str]) -> Registry {
    let mut registry = Registry::new(every(), Path::new("home"));
    registry.load(files, at(0));
    for folder in repositories {
        registry.add_repository(&root(folder), files);
    }
    registry
}

/// The files that a launch and a rotation of the project below are refused for, where a worker is
/// placed on the account of its session with the person told.
fn refused(snapshot: &Snapshot) -> Vec<String> {
    let placement = running("client");
    let of = SessionId::new(at(0), [8; RANDOM_BYTES]);
    let mut both = [For::Launch, For::Rotation { of, placement }].map(|for_| {
        let Err(Refused::Unread { problems }) = asked(snapshot, for_) else {
            panic!("the limits are not known");
        };
        problems.into_iter().map(|one| one.file).collect::<Vec<_>>()
    });
    assert!(!both[0].is_empty(), "a refusal names a file");
    assert_eq!(both[0], both[1]);
    assert_eq!(worker(snapshot, "client"), Ok(("client", OfLists::Unread)));
    core::mem::take(&mut both[0])
}

/// What a folder is called in a problem.
fn folder(path: &str) -> String {
    let names = path.split('/');
    let path: PathBuf = names.collect();
    path.display().to_string()
}

#[test]
fn a_folder_of_the_kept_projects_that_cannot_be_listed_refuses_the_launch_and_is_named() {
    let files = Memory::new();
    keep(&files, "clients", TOP, "");
    keep(
        &files,
        "clients/acme",
        BELOW,
        "[limits]\naccounts = [\"own\"]\n",
    );
    let mut kept = registry(&files, &[]);
    assert_eq!(launch(&kept.current()), Ok("own"));
    for (seconds, named) in [
        (60, "home/projects"),
        (180, "home/projects/clients"),
        (300, "home/projects/clients/acme"),
    ] {
        let unlisted = Unlisted(&files, named.split('/').collect());
        let never = registry(&unlisted, &[]).current();
        assert_eq!(refused(&never), [folder(named)], "never read");
        // So it is for a session that works in the folder of the project itself.
        let acme = Origin::Root(Root::Kept {
            home: PathBuf::from("home"),
            path: FilePath::new("clients/acme").expect("a path"),
        });
        let unread = limited(&never, id(BELOW), Some(&acme)).expect_err("a folder is not listed");
        let told: Vec<_> = unread.problems.into_iter().map(|one| one.file).collect();
        assert_eq!(told, [folder(named)]);
        kept.scan(&unlisted, at(seconds));
        // What it had read of the folder holds. Of a project that no file declares nobody knows
        // whether the folder has its file by now.
        assert_eq!(launch(&kept.current()), Ok("own"), "had read");
        let other = limited(&kept.current(), id(NOWHERE), None).expect_err("not known");
        let told: Vec<_> = other.problems.into_iter().map(|one| one.file).collect();
        assert_eq!(told, [folder(named)]);
        kept.scan(&files, at(seconds + 60));
        assert_eq!(launch(&kept.current()), Ok("own"), "listed again");
    }
}

#[test]
fn a_home_that_cannot_be_listed_refuses_what_no_file_declares_and_is_named() {
    let files = Memory::new();
    keep(&files, "clients", TOP, "");
    let unlisted = Unlisted(&files, PathBuf::from("home"));
    assert_eq!(
        refused(&registry(&unlisted, &[]).current()),
        [folder("home")]
    );
    // A project whose file is found all the same is held by it.
    keep(&files, "acme", BELOW, "[limits]\naccounts = [\"own\"]\n");
    let unlisted = Unlisted(&files, PathBuf::from("home"));
    assert_eq!(launch(&registry(&unlisted, &[]).current()), Ok("own"));
}

#[test]
fn a_folder_whose_name_no_path_can_hold_may_hold_the_project_and_is_named() {
    let files = Memory::new();
    keep(&files, "clients", TOP, "");
    // No file declares the project, and each one there reads.
    assert_eq!(launch(&registry(&files, &[]).current()), Ok("client"));
    for within in ["home/projects", "home/projects/clients"] {
        let unnamed = Unnamed(&files, within.split('/').collect());
        let named = refused(&registry(&unnamed, &[]).current());
        assert_eq!(named, [folder(&format!("{within}/{UNNAMED}"))]);
    }
}

#[test]
fn a_kept_project_too_deep_to_be_found_refuses_the_launch_and_its_folder_is_named() {
    let files = Memory::new();
    let deep: Vec<String> = (0..40).map(|depth| format!("d{depth}")).collect();
    let deep = deep.join("/");
    keep(&files, &deep, BELOW, "[limits]\naccounts = [\"own\"]\n");
    let named = refused(&registry(&files, &[]).current());
    assert_eq!(named.len(), 1);
    let file = Path::new("home/projects").join(&deep);
    let folder = Path::new(&named[0]);
    assert!(file.starts_with(folder) && folder != Path::new("home/projects"));
}

#[test]
fn a_repository_below_a_kept_project_that_is_not_found_names_the_folder_too() {
    let files = Memory::new();
    keep(&files, "top", TOP, "[limits]\naccounts = [\"own\"]\n");
    write(&files, "below", BELOW, BELOW_READS);
    assert_eq!(launch(&registry(&files, &["below"]).current()), Ok("own"));
    let unlisted = Unlisted(&files, "home/projects".split('/').collect());
    let named = refused(&registry(&unlisted, &["below"]).current());
    assert_eq!(named, [file("below"), folder("home/projects")]);
}

#[test]
fn a_checkout_that_can_no_longer_be_listed_holds_the_work_of_a_lax_worktree() {
    let files = Memory::new();
    let strict = "name = \"below\"\n[limits]\naccounts = [\"tag:own\"]\n";
    write(&files, "main", BELOW, strict);
    write(&files, "tree", BELOW, "name = \"below\"\n");
    let mut registry = registry(&files, &["main", "tree"]);
    assert_eq!(launch(&registry.current()), Ok("own"));
    let unlisted = Unlisted(&files, root("main").join(".hive"));
    registry.scan(&unlisted, at(60));
    let snapshot = registry.current();
    assert_eq!(launch(&snapshot), Ok("own"));
    let tree = Origin::Root(Root::Repository(root("tree")));
    let known = limited(&snapshot, id(BELOW), Some(&tree)).expect("the files hold");
    assert_eq!(known.len(), 1);
    assert_eq!(of_list(&known, None).len(), 1, "the strict one refuses");
}

#[test]
fn a_project_file_under_a_wrong_name_refuses_the_launch_and_is_named() {
    let listed = "name = \"below\"\n[limits]\naccounts = [\"tag:own\"]\n";
    let text = format!("id = \"{BELOW}\"\n{listed}");
    let hive = root("main").join(".hive");
    let own = Origin::Root(Root::Repository(root("main")));
    for (name, told) in [
        ("Project.toml", "Project.toml"),
        ("project.toml/notes.txt", "project.toml"),
    ] {
        let told = hive.join(told).display().to_string();
        let files = Memory::new();
        files.write(&hive.join(name), text.as_bytes());
        let snapshot = registry(&files, &["main"]).current();
        assert_eq!(refused(&snapshot), std::slice::from_ref(&told));
        // So it is where another checkout has the file under its name and no list.
        write(&files, "tree", BELOW, "name = \"below\"\n");
        let snapshot = registry(&files, &["main", "tree"]).current();
        let unread = limited(&snapshot, id(BELOW), Some(&own)).expect_err("not known");
        let files_of: Vec<_> = unread.problems.into_iter().map(|one| one.file).collect();
        assert_eq!(files_of, [told]);
    }
    // Beside the file itself it is a file that no kind reads.
    let files = Memory::new();
    write(&files, "main", BELOW, listed);
    files.write(&hive.join("Project.toml"), text.as_bytes());
    let snapshot = registry(&files, &["main"]).current();
    assert!(limited(&snapshot, id(BELOW), Some(&own)).is_ok());
    assert_eq!(launch(&snapshot), Ok("own"));
    // Where the file itself does not read, it is named first: that is the one to mend.
    write(&files, "main", BELOW, "name = 3\n");
    let snapshot = registry(&files, &["main"]).current();
    let named = ["project.toml", "Project.toml"].map(|name| hive.join(name).display().to_string());
    assert_eq!(refused(&snapshot), named);
}

#[test]
fn a_checkout_that_was_not_added_refuses_the_launch_and_is_named() {
    let files = Memory::new();
    let listed = "name = \"below\"\n[limits]\naccounts = [\"tag:own\"]\n";
    write(&files, "below", BELOW, listed);
    let own = Origin::Root(Root::Repository(root("below")));
    let launch = |snapshot: &Snapshot| {
        let read = limited(snapshot, id(BELOW), Some(&own));
        weighed(&read, For::Launch, Spends(Spent::NONE))
    };
    // The daemon starts with the home alone, and a session adds its checkout.
    let mut registry = Registry::new(every(), Path::new("home"));
    let never = launch(&registry.current());
    registry.load(&files, at(0));
    let home_alone = launch(&registry.current());
    for (refused, named, why) in [
        (never, "<registry>".to_owned(), "was not loaded yet"),
        (home_alone, file("below"), "is not loaded"),
    ] {
        let Err(Refused::Unread { problems }) = refused else {
            panic!("{why}");
        };
        let [problem] = &problems[..] else {
            panic!("one problem: {problems:?}");
        };
        assert_eq!(problem.file, named);
        assert!(problem.message.contains(why), "{problem:?}");
    }
    registry.add_repository(&root("below"), &files);
    assert_eq!(launch(&registry.current()), Ok(("own", OfLists::Asked)));
}

#[test]
fn a_session_that_takes_the_limits_out_of_its_worktree_is_held_by_the_other_checkout() {
    let files = Memory::new();
    let limits = "name = \"below\"\n[limits]\nbudget_per_day_usd = 10\naccounts = [\"tag:own\"]\n";
    let bare = "name = \"below\"\n";
    write(&files, "main", BELOW, limits);
    write(&files, "tree", BELOW, limits);
    let mut registry = registry(&files, &["main", "tree"]);
    let own = Origin::Root(Root::Repository(root("tree")));
    let read = |registry: &Registry| limited(&registry.current(), id(BELOW), Some(&own));
    let client = |read: &Result<Vec<Limited>, Unread>| {
        let for_ = For::Worker {
            parent: AgentId::new(at(0), [6; RANDOM_BYTES]),
            placement: running("client"),
        };
        weighed(read, for_, Spends(Spent::NONE)).map(|(account, _)| account)
    };
    let mut both = vec![file("main"), file("tree")];
    for (seconds, text) in [(0, limits), (60, bare)] {
        write(&files, "tree", BELOW, text);
        registry.scan(&files, at(seconds));
        let read = read(&registry);
        // The list and the cap of the main checkout hold still, and it is the one that is named.
        assert_eq!(
            client(&read),
            Err(Refused::NoAccount {
                parent: account_of(&running("client"))
            })
        );
        let tagged = listed()
            .into_iter()
            .find(|one| one.name.as_str() == "client");
        assert_eq!(of_list(known(&read), tagged.as_ref()), both);
        let spent = weighed(&read, For::Launch, Spends::dollars("10"));
        let Err(Refused::Budget { bound, .. }) = spent else {
            panic!("the cap is spent: {spent:?}");
        };
        assert_eq!(of_cap(known(&read), &bound.standing.budget), both);
        both.pop();
    }
    // A limit is gone once no loaded checkout has it.
    write(&files, "main", BELOW, bare);
    registry.scan(&files, at(120));
    assert_eq!(client(&read(&registry)), Ok("client"));
}

#[test]
fn a_session_that_moves_its_project_in_the_tree_frees_no_worker_of_what_stands_above() {
    let files = Memory::new();
    let top = "name = \"top\"\n[limits]\nbudget_per_day_usd = 40\naccounts = [\"tag:own\"]\n";
    let below = "name = \"below\"\nparent = \"top\"\n";
    write(&files, "top", TOP, top);
    write(&files, "main", BELOW, below);
    write(&files, "tree", BELOW, below);
    let mut registry = registry(&files, &["top", "main", "tree"]);
    let own = Origin::Root(Root::Repository(root("tree")));
    let worker = |on: &str| For::Worker {
        parent: AgentId::new(at(0), [6; RANDOM_BYTES]),
        placement: running(on),
    };
    // The session writes the file of its own worktree. Each of these says that the project stands
    // elsewhere, or that something else stands above it.
    for (seconds, project, text, told) in [
        (60, BELOW, "name = \"below\"\n", Some("tree")),
        (
            120,
            BELOW,
            "name = \"other\"\nparent = \"top\"\n",
            Some("tree"),
        ),
        (180, MIDDLE, "name = \"top\"\n", Some("tree")),
        (240, TOP, "name = \"elsewhere\"\n", Some("tree")),
        (300, TOP, "name = \"top\"\n", None),
        (360, BELOW, below, None),
    ] {
        write(&files, "tree", project, text);
        registry.scan(&files, at(seconds));
        let read = limited(&registry.current(), id(BELOW), Some(&own));
        let case = format!("{project}: {text}");
        let named = match &read {
            Ok(_) => None,
            Err(unread) => Some(unread.problems.iter().map(|one| one.file.clone()).collect()),
        };
        assert_eq!(named, told.map(|folder| vec![file(folder)]), "{case}");
        // The list of the top rules the account out still, and its cap is spent for the other.
        let refused = weighed(&read, worker("client"), Spends(Spent::NONE));
        let parent = account_of(&running("client"));
        assert_eq!(refused, Err(Refused::NoAccount { parent }), "{case}");
        let mut accounts = listed().into_iter();
        let client = accounts.find(|one| one.name.as_str() == "client");
        assert_eq!(
            of_list(known(&read), client.as_ref()),
            [file("top")],
            "{case}"
        );
        let placed = weighed(&read, worker("own"), Spends::dollars("39"));
        assert!(matches!(placed, Ok(("own", _))), "{case}: {placed:?}");
        let Err(Refused::Budget { bound, .. }) =
            weighed(&read, worker("own"), Spends::dollars("40"))
        else {
            panic!("the day of the top is spent: {case}");
        };
        assert_eq!(
            bound.standing.budget.place,
            Place::Project(id(TOP)),
            "{case}"
        );
        assert_eq!(of_cap(known(&read), &bound.standing.budget), [file("top")]);
    }
}

#[test]
fn a_cap_of_a_file_refuses_the_work_and_its_file_is_named() {
    // The project below is sealed, which stops no cap of the one above it.
    let files = Memory::new();
    write(
        &files,
        "below",
        BELOW,
        "name = \"below\"\nparent = \"top\"\nsealed = true\n[limits]\nbudget_per_run_usd = 50\nbudget_per_day_usd = 50\naccounts = [\"tag:own\"]\n",
    );
    for (cap, place) in [
        (
            "budget_per_run_usd",
            Place::Run(RunId::new(at(0), [5; RANDOM_BYTES])),
        ),
        ("budget_per_day_usd", Place::Project(id(TOP))),
    ] {
        write(
            &files,
            "top",
            TOP,
            &format!("name = \"top\"\n[limits]\n{cap} = 40\n"),
        );
        let read = limited(&start(&files, 0).current(), id(BELOW), None);
        let launch = |spent: &str| weighed(&read, For::Launch, Spends::dollars(spent));
        assert_eq!(launch("39"), Ok(("own", OfLists::Asked)), "{cap}");
        for spent in ["40", "39.99999"] {
            let Err(Refused::Budget { bound, .. }) = launch(spent) else {
                panic!("{cap}: 15 micro-dollars do not fit beside {spent}");
            };
            assert_eq!(bound.standing.budget.place, place);
            assert_eq!(of_cap(known(&read), &bound.standing.budget), [file("top")]);
        }
    }
}

#[test]
fn a_cap_above_a_file_that_does_not_read_holds_a_worker() {
    let files = Memory::new();
    let top = "name = \"top\"\n[limits]\nbudget_per_day_usd = 40\naccounts = [\"tag:own\"]\n";
    write(&files, "top", TOP, top);
    write(&files, "middle", MIDDLE, "name = \n");
    write(
        &files,
        "below",
        BELOW,
        "name = \"below\"\nparent = \"top/middle\"\n",
    );
    let snapshot = registry(&files, &["top", "middle", "below"]).current();
    let read = limited(&snapshot, id(BELOW), None);
    let worker = |spent: &str| {
        let for_ = For::Worker {
            parent: AgentId::new(at(0), [6; RANDOM_BYTES]),
            placement: running("client"),
        };
        weighed(&read, for_, Spends::dollars(spent))
    };
    // The file between may seal its project, so the list of the top is not known to hold.
    assert_eq!(worker("39"), Ok(("client", OfLists::Unread)));
    let Err(Refused::Budget { bound, .. }) = worker("40") else {
        panic!("the day of the top is spent");
    };
    assert_eq!(bound.standing.budget.place, Place::Project(id(TOP)));
    assert_eq!(of_cap(known(&read), &bound.standing.budget), [file("top")]);
    assert_eq!(refused(&snapshot), [file("below"), file("middle")]);
}

/// Of many checkouts the same is said at once as of each alone, for a project that another file declares.
#[test]
fn the_files_of_many_checkouts_that_never_read_are_named_as_each_is_alone() {
    let files = Memory::new();
    write(&files, "top", TOP, "name = \"top\"\n");
    write(&files, "old", TOP, "name = \n");
    write(&files, "older", TOP, "x = 1\n");
    let folders = ["top", "old", "older", "empty"];
    let mut registry = Registry::new(every(), Path::new("home"));
    registry.load(&files, at(0));
    for folder in folders {
        registry.add_repository(&root(folder), &files);
    }
    let snapshot = registry.current();
    let checkouts = [&folders[..], &["never-added"]].concat();
    let checkouts = checkouts
        .iter()
        .map(|one| Origin::Root(Root::Repository(root(one))));
    let checkouts: Vec<Origin> = checkouts.collect();
    let mut alone = Vec::new();
    for one in &checkouts {
        let read = limited(&snapshot, id(TOP), Some(one));
        alone.extend(read.err().into_iter().flat_map(|of| of.problems));
    }
    let of_all = not_loaded(&snapshot, &checkouts);
    assert_eq!(of_all, alone);
    let named: BTreeSet<String> = of_all.into_iter().map(|one| one.file).collect();
    let says = ["old", "older", "never-added"].map(file);
    assert_eq!(named, BTreeSet::from(says));
    // Named twice it is said once.
    let twice = [checkouts[1].clone(), checkouts[1].clone()];
    assert_eq!(
        not_loaded(&snapshot, &twice),
        not_loaded(&snapshot, &twice[..1])
    );
}

/// Words may name the first files alone, so the one of the checkout of the work goes before the others, whichever its
/// place is among those that disagree.
#[test]
fn of_files_that_disagree_that_of_the_work_goes_first() {
    let files = Memory::new();
    let folders = ["a", "b", "c", "d"];
    for (n, folder) in folders.iter().enumerate() {
        let name = if n == 0 { "top" } else { "other" };
        write(&files, folder, TOP, &format!("name = \"{name}\"\n"));
    }
    let snapshot = registry(&files, &folders).current();
    let named = |own: Option<&str>| {
        let own = own.map(|own| Origin::Root(Root::Repository(root(own))));
        let read = limited(&snapshot, id(TOP), own.as_ref());
        let problems = read.expect_err("they disagree").problems;
        let named: Vec<String> = problems.into_iter().map(|one| one.file).collect();
        named
    };
    let all = ["b", "c", "d"].map(file);
    assert_eq!(named(None), all);
    assert_eq!(named(Some("a")), all);
    assert_eq!(named(Some("d")), ["d", "b", "c"].map(file));
}
