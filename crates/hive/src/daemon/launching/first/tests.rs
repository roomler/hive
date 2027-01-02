use std::collections::BTreeMap;
use std::ffi::OsString;
use std::num::NonZeroU32;

use hive_api::contract::launch::LaunchBody;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::cost::Money;
use hive_core::event::run::Ended;
use hive_core::event::{Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, PersonId, RANDOM_BYTES, RunId, SessionId};
use hive_core::place::System;
use hive_core::placement::{PlacementFields, Tier};
use hive_core::spine::RunOutcome;
use hive_core::time::Timestamp;
use hive_orch::inbox::record::Inbox;
use hive_registry::file::Disk as FilesOnDisk;
use hive_registry::kinds::sanitizer::InForce;
use hive_store::contract::{Blobs, Reader, StoreError};
use hive_store::ingest::Home;
use hive_store::ingest::places::Disk;
use hive_testkit::runner::home::Home as TestHome;

use super::*;
use crate::daemon::defined::{ProjectFolder, Tried, Watching};
use crate::daemon::hub::Checkouts;
use crate::daemon::ids::write_ids;
use crate::daemon::launched::closed;
use crate::daemon::picture::tests::over;
use crate::daemon::picture::{Person, Picture, Reported};
use crate::daemon::placing::world::link_to_folder;
use crate::daemon::served::Writing;
use crate::daemon::through::Appends;
use crate::enforce::launch::{Left, NoLaunch};
use crate::sanitizer::tests::guarding;
use crate::setup::claude::files::OsFiles;
use crate::setup::claude::{Context, OsDaemon, run as setup};

/// The project of the tests, and another one.
const SHOP: &str = "019af463-8f9b-7001-8203-040506070809";
const FARM: &str = "019af463-8f9b-7002-8203-040506070809";

mod keyed;

/// An account that pays by a login, and one that pays by a key.
const BY_LOGIN: &str = "019af463-8f9b-7003-8203-040506070809";
const BY_KEY: &str = "019af463-8f9b-7004-8203-040506070809";

/// The first time of the tests.
fn start() -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
}

/// The id of a test, by its bytes.
fn node(n: u8) -> NodeId {
    NodeId::new(start(), [n; RANDOM_BYTES])
}

/// A home with the projects `shop` and `farm`, each with a folder, the person's folder, and what the
/// files of the home say.
struct Placed {
    home: TestHome,
    clock: Arc<SimulatedClock>,
}

impl Placed {
    fn new(label: &str) -> Self {
        let home = TestHome::new(label).expect("a home of the test");
        let placed = Self {
            home,
            clock: Arc::new(SimulatedClock::new(start())),
        };
        let ids = placed.ids();
        write_ids(&placed.hive(), &ids).unwrap_or_else(|error| panic!("the ids: {error}"));
        for (name, id) in [("shop", SHOP), ("farm", FARM)] {
            std::fs::create_dir_all(placed.folder(name)).expect("a folder of a project");
            placed.write(
                &format!("hive/projects/{name}/project.toml"),
                &format!(
                    "id = \"{id}\"\n\n[[workspace]]\npath = '{}'\n",
                    placed.named(name).display()
                ),
            );
        }
        std::fs::create_dir_all(placed.person()).expect("the person's folder");
        closed::above(&placed.home.folder().join("work"));
        placed
    }

    /// Writes the file `path` below the folder of the test, its folders made.
    fn write(&self, path: &str, text: &str) {
        let file =
            (path.split('/')).fold(self.home.folder().to_owned(), |file, name| file.join(name));
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folders of a file");
        std::fs::write(file, text).expect("a file of the test");
    }

    fn ids(&self) -> Home {
        Home {
            node: node(0x11),
            person: PersonId::new(start(), [0x12; RANDOM_BYTES]),
            unfiled: ProjectId::new(start(), [0x13; RANDOM_BYTES]),
        }
    }

    fn hive(&self) -> PathBuf {
        let home = self.home.folder().join("hive");
        std::fs::create_dir_all(&home).expect("the home of Hive");
        home
    }

    fn person(&self) -> PathBuf {
        self.home.folder().join("person")
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.home.folder().join("work").join(name)
    }

    /// How the project file of `name` names its folder: by a link where the system lets every user make one.
    fn named(&self, name: &str) -> PathBuf {
        #[cfg(unix)]
        {
            let link = self.home.folder().join(format!("link-{name}"));
            std::os::unix::fs::symlink(self.folder(name), &link).expect("a link");
            link
        }
        #[cfg(not(unix))]
        self.folder(name)
    }

    /// The seams over the files as they stand now.
    fn first(&self) -> First {
        self.first_over(&self.watching())
    }

    fn watching(&self) -> Watching {
        let watching = Watching::load(
            &self.hive(),
            self.ids(),
            Arc::clone(&self.clock) as Arc<dyn Clock>,
            Arc::new(FilesOnDisk),
            Arc::new(Disk),
            Some(self.person()),
        );
        // A profile whose folder is not there has no key, which the daemon says and which is no problem.
        let said = watching.said().unwrap_or_default();
        assert!(
            said.is_empty() || (said.contains("have no key") && !said.contains("; ")),
            "the files of the test have no problem: {said}"
        );
        watching
    }

    /// The seams over the files of `watching`.
    fn first_over(&self, watching: &Watching) -> First {
        let policy = self.policy();
        First {
            vault: super::keyed::of_the_home(&watching.files()),
            paying: Mutex::default(),
            files: watching.files(),
            managed: vec![self.home.folder().join("managed.json")],
            policy: Box::new(move || match std::fs::read_to_string(&policy) {
                Ok(text) => Ok(Some(text)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error),
            }),
            looked: Mutex::default(),
            left: Some(Named::over(&self.hive(), Arc::clone(&self.clock) as _)),
        }
    }

    /// The file that stands for the policy which the keys of the user hold.
    fn policy(&self) -> PathBuf {
        self.home.folder().join("policy.json")
    }

    /// Sets up the profile in the folder `profile` for the home, as `hive setup claude` does.
    fn set_up(&self, profile: &Path) {
        std::fs::create_dir_all(profile).expect("the folder of a profile");
        let (home, person) = (self.hive(), self.person());
        let binary = self.home.folder().join("hive.exe");
        let cx = Context {
            home: &home,
            files: &OsFiles,
            env: &|_: &str| -> Option<OsString> { None },
            user: Some(&person),
            binary: &binary,
            node: Some(self.ids().node),
            system: System::here(),
            daemon: &OsDaemon {
                home: &home,
                binary: &binary,
            },
        };
        let words = ["--config-dir", profile.to_str().expect("text")];
        let mut errors = Vec::new();
        let code = setup(&words, &cx, &mut Vec::new(), &mut errors);
        assert_eq!(
            format!("{code:?}"),
            format!("{:?}", std::process::ExitCode::SUCCESS),
            "{}",
            String::from_utf8_lossy(&errors)
        );
    }
}

/// The project of this id.
fn project(id: &str) -> ProjectId {
    id.parse().expect("an id of a project")
}

/// The account of this id in the person's list.
fn account_of(id: &str) -> AccountRef {
    AccountRef::Listed {
        account: id.parse().unwrap_or_else(|_| panic!("an id of an account")),
    }
}

/// A session placed in `place`, on `account`.
fn placed(node: NodeId, workspace: WorkspaceId, account: Option<AccountRef>) -> Placement {
    Placement::new(PlacementFields::Observed {
        harness: harness(),
        node,
        workspace,
        model: None,
        effort: None,
        account,
    })
    .expect("a placement")
}

/// The profile of a launch that `first` lets start, as the job asks for it after the look.
fn starts(first: &First, placement: &Placement) -> io::Result<PathBuf> {
    first.goes_by(Some(&first.looks(placement.workspace(), None, None)));
    first.lets(placement)?;
    Profiles::profile(first, placement)
}

/// The folder of a launch of `project` in `placement`, as the job asks for it after the look.
fn starts_in(first: &First, project: ProjectId, placement: &Placement) -> io::Result<PathBuf> {
    first.goes_by(Some(&first.looks(placement.workspace(), None, None)));
    Workspaces::workspace(first, project, placement)
}

/// The words in which `refused` says what is missing.
fn words<T>(refused: io::Result<T>) -> String {
    let error = refused.err().expect("a refusal");
    let not = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<NotLaunched>());
    not.expect("words for the person").to_string()
}

/// The places of the files by the name of their folder.
fn places(first: &First) -> BTreeMap<String, ProjectFolder> {
    let places = first.files.folders(&first.files.snapshot()).into_iter();
    places
        .map(|place| {
            let folder = PathBuf::from(place.folder.as_str());
            let name = folder.file_name().expect("a name").to_string_lossy();
            (name.into_owned(), place)
        })
        .collect()
}

/// A session is launched in a folder that a project file declares for its project on this node, and the
/// folder is the one of which the harness will report the workspace. Every other one is refused in words
/// that name the project and no folder.
#[test]
fn a_launch_gets_the_folder_that_its_project_declares_and_no_other() {
    let here = Placed::new("first-workspace");
    let first = here.first();
    let of = places(&first);
    assert_eq!(of.len(), 2, "the premise");
    let shop = &of["shop"];
    assert_eq!(shop.project, project(SHOP));
    assert_eq!(shop.workspace, shop.folder.workspace(node(0x11)));
    let asked =
        |project, node, workspace| starts_in(&first, project, &placed(node, workspace, None));
    let given = asked(project(SHOP), node(0x11), shop.workspace).expect("the folder");
    assert_eq!(given, PathBuf::from(shop.folder.as_str()));
    let unknown = WorkspaceId::derived(node(0x11), "elsewhere");
    for (refused, says) in [
        (
            asked(project(SHOP), node(0x12), shop.workspace),
            "on another node",
        ),
        (
            asked(project(SHOP), node(0x11), unknown),
            "No project file on this node declares the folder of this launch, and a session is launched in a folder of the project shop alone",
        ),
        (
            asked(project(SHOP), node(0x11), of["farm"].workspace),
            "belongs to the project farm, and the launch names the project shop",
        ),
    ] {
        let words = words(refused);
        assert!(words.contains(says), "{words}");
        let folder = here.home.folder().display().to_string();
        assert!(!words.contains(&folder), "{words} names a folder");
    }
    std::fs::remove_dir(here.folder("shop")).expect("the folder goes");
    let gone = words(asked(project(SHOP), node(0x11), shop.workspace));
    assert!(gone.contains("is not there any more"), "{gone}");
    link_to_folder(&here.folder("farm"), &here.folder("shop"));
    let moved = words(asked(project(SHOP), node(0x11), shop.workspace));
    assert!(moved.contains("leads to another folder now"), "{moved}");
}

/// Two projects name one folder, one of them through a link. Its sessions are filed under the project of the first
/// file that names it, so a launch into it is one of that project. One that names the other project is refused in
/// words that name both.
#[test]
fn a_folder_that_two_projects_name_is_launched_in_for_the_one_that_files_it() {
    let here = Placed::new("first-two-names");
    let link = here.home.folder().join("link-to-farm");
    link_to_folder(&here.folder("farm"), &link);
    here.write(
        "hive/projects/shop/project.toml",
        &format!(
            "id = \"{SHOP}\"\n\n[[workspace]]\npath = '{}'\n",
            link.display()
        ),
    );
    let first = here.first();
    let of = places(&first);
    let farm = &of["farm"];
    assert_eq!((of.len(), farm.project), (1, project(FARM)), "the premise");
    let asked = |project| {
        let placed = placed(node(0x11), farm.workspace, None);
        starts_in(&first, project, &placed)
    };
    let given = asked(project(FARM)).expect("the folder");
    assert_eq!(given, PathBuf::from(farm.folder.as_str()));
    let words = words(asked(project(SHOP)));
    let says = "belongs to the project farm, and the launch names the project shop";
    assert!(words.contains(says), "{words}");
}

/// The job of a launch goes by what the look before it found, and asks no disk: what goes behind the look changes nothing in it,
/// and the next look says that it is gone. A job for which nobody looked in time launches nothing.
#[test]
fn the_job_of_a_launch_goes_by_the_look_before_it() {
    const WHERE: &str = "First::found in crates/hive/src/daemon/launching/first.rs";
    let here = Placed::new("first-by-the-look");
    let default = here.person().join(".claude");
    here.set_up(&default);
    let first = here.first();
    let shop = &places(&first)["shop"];
    let placed = placed(node(0x11), shop.workspace, None);
    let given = || {
        let folder = Workspaces::workspace(&first, project(SHOP), &placed)?;
        first.lets(&placed)?;
        Ok((folder, Profiles::profile(&first, &placed)?))
    };
    let looks = || first.looks(shop.workspace, None, None);

    let looked = looks();
    first.goes_by(Some(&looked));
    let both = (PathBuf::from(shop.folder.as_str()), default.clone());
    assert_eq!(given().expect("both are there"), both, "{WHERE}");
    std::fs::remove_dir(here.folder("shop")).expect("the folder goes");
    std::fs::rename(&default, here.person().join("away")).expect("the profile goes");
    assert_eq!(given().expect("as the look found them"), both, "{WHERE}");

    first.goes_by(Some(&looks()));
    let gone = words(given());
    assert!(gone.contains("is not there any more"), "{gone}: {WHERE}");
    std::fs::create_dir(here.folder("shop")).expect("the folder is back");
    first.goes_by(Some(&looks()));
    let gone = words(given());
    assert!(
        !gone.contains("is not there any more"),
        "the folder is there: {gone}"
    );

    let elsewhere = Looked {
        workspace: places(&first)["farm"].workspace,
        ..looked.clone()
    };
    for not_looked in [None, Some(&elsewhere)] {
        first.goes_by(not_looked);
        let late = words(given());
        assert!(late.contains("did not look in time"), "{late}: {WHERE}");
    }
}

/// What the files say may change between the look before a launch and its job. The job starts nothing by such a look, and the
/// next one, behind a look of its own, goes by what the files say then.
#[test]
fn a_launch_goes_by_no_look_from_before_its_files_changed() {
    const WHERE: &str =
        "First::goes_by and First::profile_found in crates/hive/src/daemon/launching/first.rs";
    let here = Placed::new("first-files-change");
    let account = |profile: &str| {
        here.set_up(&here.person().join(profile));
        here.write(
            "hive/accounts.toml",
            &format!("[[account]]\nid = \"{BY_LOGIN}\"\nname = \"studio\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n[[account.profile]]\nharness = \"claude-code\"\nconfig_dir = \"~/{profile}\"\n"),
        );
    };
    account("one");
    let before = here.first();
    let shop = places(&before)["shop"].clone();
    let placed = placed(node(0x11), shop.workspace, Some(account_of(BY_LOGIN)));
    let looked = before.looks(shop.workspace, None, None);
    let given = |first: &First, looked: &Looked| {
        first.goes_by(Some(looked));
        first.lets(&placed)?;
        Workspaces::workspace(first, project(SHOP), &placed)?;
        Profiles::profile(first, &placed)
    };
    let one = given(&before, &looked).expect("nothing changed");
    assert_eq!(one, here.person().join("one"), "the premise");

    account("two");
    let late = words(given(&here.first(), &looked));
    assert!(
        late.contains("changed meanwhile"),
        "another profile: {late}: {WHERE}"
    );
    let now = here.first();
    let two = given(&now, &now.looks(shop.workspace, None, None)).expect("it looks anew");
    assert_eq!(two, here.person().join("two"), "{WHERE}");

    let looked = now.looks(shop.workspace, None, None);
    here.write(
        "hive/projects/farm/project.toml",
        &format!(
            "id = \"{FARM}\"\n\n[[workspace]]\npath = '{}'\n",
            here.folder("shop").display()
        ),
    );
    here.write(
        "hive/projects/shop/project.toml",
        &format!("id = \"{SHOP}\"\n"),
    );
    let now = here.first();
    let late = words(given(&now, &looked));
    assert!(
        late.contains("changed meanwhile"),
        "another project: {late}: {WHERE}"
    );
    let farm = words(given(&now, &now.looks(shop.workspace, None, None)));
    assert!(
        farm.contains("belongs to"),
        "it looks anew: {farm}: {WHERE}"
    );
}

/// The project of a repository.
const TILL: &str = "019af463-8f9b-7005-8203-040506070809";

/// A daemon that has read no repository, and goes by the picture of the disk.
struct Repositories {
    first: First,
    picture: Picture,
    checkouts: Arc<dyn Checkouts>,
}

impl Repositories {
    fn over(here: &Placed) -> Self {
        let watching = here.watching();
        let person = Person {
            homes: vec![here.hive()],
            whose: watching.whose(),
        };
        let disk = (Arc::new(FilesOnDisk) as _, Arc::new(Disk) as _);
        let picture = over(disk, person, &here.clock);
        Self {
            first: here.first_over(&watching),
            checkouts: watching.checkouts_by(Some(here.person()), &picture),
            picture,
        }
    }

    /// The first hook of a session in `folder` has its checkouts taken up.
    fn starts_in(&self, folder: &Folder) {
        let of = Reported::by_a_hook(folder.clone());
        let is_known = || self.checkouts.is_known(&of, None);
        let within = std::time::Duration::from_mins(1);
        (self.picture).finds_out(&of, (self.picture.now(), within), is_known);
        let known = self.checkouts.known_below(&of, None);
        known.map(drop).expect("the disk answers");
    }

    /// The files of a launch into `folder`, where it brings a checkout, and what takes that up.
    fn tries(&self, folder: &Folder) -> (Tried, OtherFiles) {
        let tried = self.checkouts.tried(&Reported::by_a_hook(folder.clone()));
        let tried = tried.expect("the disk answers").expect("a new checkout");
        let files = OtherFiles {
            snapshot: tried.grounds().stands(None).snapshot,
            before: tried.named_before().to_vec(),
        };
        (tried, files)
    }

    /// What the job of a launch gets that looked before by `files`, or by those of the daemon. It asks for the definitions of the
    /// run behind the placement, as `launched/commands.rs` does.
    fn gives(
        &self,
        project: ProjectId,
        workspace: WorkspaceId,
        files: Option<OtherFiles>,
    ) -> (Result<PathBuf, String>, run::Defined) {
        let first = &self.first;
        let placed = placed(node(0x11), workspace, None);
        first.goes_by(Some(&first.looks(workspace, None, files)));
        let folder = Workspaces::workspace(first, project, &placed);
        let folder = folder.and_then(|folder| first.lets(&placed).map(|()| folder));
        let folder = folder.map_err(|not| words::<()>(Err(not)));
        (folder, first.defined(project).expect("the definitions"))
    }
}

/// The folder of `path` as the system has it.
fn there(path: &Path) -> Folder {
    let folder = Folder::new(path.display().to_string()).expect("a folder");
    let found = hive_store::ingest::places::Resolve::resolve(&Disk, &folder);
    found.resolved.expect("it stands")
}

/// A launch into a checkout that the daemon has not read gets from the seams what it gets once a session started there:
/// its folder or the refusal of it, for the project that files the folder, and the definitions of its run. The daemon has
/// none of it meanwhile.
#[test]
fn a_launch_into_a_new_checkout_gets_what_it_gets_after_a_session_there() {
    const WHERE: &str = "First::snapshot in crates/hive/src/daemon/launching/first.rs";
    for (folder, project, project_file, says) in [
        (
            "till",
            TILL,
            format!("id = \"{TILL}\"\nname = \"till\"\n"),
            None,
        ),
        // The home lists the folder for the project farm.
        (
            "farm",
            TILL,
            format!("id = \"{TILL}\"\nname = \"till\"\n"),
            Some("belongs to the project farm, and the launch names the project till"),
        ),
        (
            "farm",
            FARM,
            format!("id = \"{TILL}\"\nname = \"till\"\n"),
            None,
        ),
        // The repository declares a project that the home has in another folder.
        (
            "till",
            SHOP,
            format!("id = \"{SHOP}\"\nname = \"shop\"\n"),
            None,
        ),
        (
            "till",
            TILL,
            "id = \n".to_owned(),
            Some("No project file on this node declares the folder"),
        ),
    ] {
        let told = format!("{folder}, {project_file}: {WHERE}");
        let here = Placed::new("first-new-checkout");
        here.set_up(&here.person().join(".claude"));
        here.write(
            &format!("work/{folder}/.git/HEAD"),
            "ref: refs/heads/main\n",
        );
        here.write(&format!("work/{folder}/.hive/project.toml"), &project_file);
        let [ahead, after] = [(); 2].map(|()| Repositories::over(&here));
        let folder = there(&here.folder(folder));
        let workspace = folder.workspace(node(0x11));
        let project: ProjectId = project.parse().expect("an id");

        let before = ahead.gives(project, workspace, None);
        let (tried, files) = ahead.tries(&folder);
        let own = ahead.gives(project, workspace, Some(files));
        assert_eq!(ahead.gives(project, workspace, None), before, "{told}");
        after.starts_in(&folder);
        let expected = after.gives(project, workspace, None);
        assert_eq!(own, expected, "{told}");
        match (own.0, says) {
            (Ok(given), None) => assert_eq!(given, PathBuf::from(folder.as_str()), "{told}"),
            (Err(words), Some(says)) => {
                assert!(words.contains(says), "{words}: {told}");
                let names = words.contains(&here.home.folder().display().to_string());
                assert!(!names, "{words} names a folder: {told}");
            }
            (given, says) => panic!("{given:?} and not {says:?}: {told}"),
        }
        tried.is_taken_up(&*ahead.checkouts).expect("it is known");
        assert_eq!(ahead.gives(project, workspace, None), expected, "{told}");
    }
}

/// The job goes by the look with the files of a new checkout while the files of the daemon are those of before, and once
/// they have that checkout, as where another launch into it was recorded in between. Where anything else changed, the
/// launch waits for a look anew.
#[test]
fn a_look_by_the_files_of_a_launch_counts_until_other_files_changed() {
    const WHERE: &str = "First::is_of_now in crates/hive/src/daemon/launching/first.rs";
    let here = Placed::new("first-new-changes");
    here.set_up(&here.person().join(".claude"));
    for (name, id) in [("till", TILL), ("other", BY_KEY)] {
        here.write(&format!("work/{name}/.git/HEAD"), "ref: refs/heads/main\n");
        let text = format!("id = \"{id}\"\nname = \"{name}\"\n");
        here.write(&format!("work/{name}/.hive/project.toml"), &text);
    }
    let [till, other] = ["till", "other"].map(|name| there(&here.folder(name)));
    let placed = placed(node(0x11), till.workspace(node(0x11)), None);
    for (starts_in, counts) in [(None, true), (Some(&till), true), (Some(&other), false)] {
        let daemon = Repositories::over(&here);
        let (_, files) = daemon.tries(&till);
        let looked = (daemon.first).looks(placed.workspace(), None, Some(files.clone()));
        assert_eq!(looked.files, Some(files), "{WHERE}");
        if let Some(folder) = starts_in {
            daemon.starts_in(folder);
        }
        daemon.first.goes_by(Some(&looked));
        let given = daemon.first.lets(&placed);
        assert_eq!(given.is_ok(), counts, "{starts_in:?}: {WHERE}");
        if !counts {
            let late = words(given);
            assert!(late.contains("changed meanwhile"), "{late}: {WHERE}");
        }
    }
}

/// The text of the folder that a launch names is what the command left in the home (`launching/named.rs`).
#[test]
fn the_look_before_a_launch_has_the_folder_that_the_command_left() {
    let here = Placed::new("first-left");
    let first = here.first();
    let folder = there(&here.folder("shop"));
    let named = folder.workspace(node(0x11));
    assert_eq!(first.left(named, node(0x11)), None);
    let entropy = hive_core::clock::SeededEntropy::new(5);
    let with = (
        &*here.clock as &dyn Clock,
        &entropy as &dyn hive_core::clock::Entropy,
    );
    let kept = crate::daemon::launching::named::keep(&here.hive(), &folder, with);
    let kept = kept.expect("it is left");
    assert_eq!(first.left(named, node(0x11)), Some(folder));
    drop(kept);
}

/// With no account a session runs on the default profile of the user, once setup has set it up for this
/// home, and not where its settings or those of the workspace would keep Hive out of it.
#[test]
fn a_launch_without_an_account_gets_the_default_profile_that_setup_did() {
    let here = Placed::new("first-profile");
    let workspace = places(&here.first())["shop"].workspace;
    let asked = || starts(&here.first(), &placed(node(0x11), workspace, None));
    let default = here.person().join(".claude");
    let bare = words(asked());
    assert!(bare.contains("run hive setup claude first"), "{bare}");
    here.set_up(&default);
    assert_eq!(asked().expect("the default profile"), default);
    let settings = here.folder("shop").join(".claude").join("settings.json");
    std::fs::create_dir_all(settings.parent().expect("a folder")).expect("its folder");
    for (file, text, says) in [
        (
            settings.clone(),
            r#"{"disableAllHooks":true}"#,
            "turns every hook off",
        ),
        (settings, r#"{"apiKeyHelper":"key"}"#, "sets `apiKeyHelper`"),
        (
            here.home.folder().join("managed.json"),
            r#"{"allowManagedHooksOnly":true}"#,
            "keep Hive's hooks from running",
        ),
        (
            default.join("remote-settings.json"),
            r#"{"strictPluginOnlyCustomization":["hooks"]}"#,
            "`strictPluginOnlyCustomization` in the profile's remote-settings.json",
        ),
        (
            here.policy(),
            r#"{"disableAllHooks":true}"#,
            "`disableAllHooks` in the policy in the registry of the user",
        ),
        (here.policy(), "{,}", "does not read as JSON"),
    ] {
        std::fs::write(&file, text).expect("a file of settings");
        let refused = words(asked());
        assert!(refused.contains(says), "{refused}");
        assert!(
            refused.starts_with("The session cannot start there: "),
            "{refused}"
        );
        std::fs::remove_file(file).expect("the file goes");
    }
    assert_eq!(asked().expect("the default profile"), default);
    // A folder in place of the file: nobody can say whether there is a policy.
    std::fs::create_dir(here.policy()).expect("a folder");
    let refused = words(asked());
    assert!(refused.contains("the registry of the user"), "{refused}");
    assert!(refused.contains("does not read, and it could"), "{refused}");
}

/// The seams of a launch read the policy from the key of the user that they are given, before the launch is
/// recorded and once more before it starts.
#[cfg(windows)]
#[test]
fn the_look_before_a_launch_reads_the_key_of_the_user() {
    let here = Placed::new("first-policy");
    let place = places(&here.first())["shop"].clone();
    let of_shop = placed(node(0x11), place.workspace, None);
    let default = here.person().join(".claude");
    here.set_up(&default);
    let key = crate::setup::registry::Throwaway::new("first-policy");
    let of_key = || key.key().to_owned();
    let first = First::over(here.first().files, Vec::new(), of_key());
    let seams = seams_with(here.first().files, None, Vec::new(), of_key());
    let profiles = seams.profile.expect("a seam of the profile");
    let launch = Launch::new(
        SessionId::new(start(), [6; RANDOM_BYTES]),
        of_shop.clone(),
        PathBuf::from(place.folder.as_str()),
        default,
        "Pick the apples.".to_owned(),
    );
    starts(&first, &of_shop).expect("a key that is not there holds none");
    profiles
        .still(&launch)
        .expect("a key that is not there holds none");
    key.write("Settings", r#"{"disableAllHooks":true}"#);
    for refused in [
        words(starts(&first, &of_shop)),
        words(profiles.still(&launch)),
    ] {
        assert!(refused.contains("the registry of the user"), "{refused}");
    }
}

/// An account of the person's list brings its profile on this node. One without a profile, one that is not
/// in the list, one that is known by its fingerprint alone and one whose folder is gone launch nothing, and
/// the login of each is the one that the harness keeps in its profile.
#[test]
fn a_launch_on_an_account_gets_the_profile_that_the_accounts_file_names() {
    let here = Placed::new("first-account");
    let entry = |id: &str, name: &str, kind: &str, more: &str| {
        format!(
            "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"{kind}\"\n{more}\n"
        )
    };
    let profile = |harness: &str, folder: &str| {
        format!("\n  [[account.profile]]\n  harness = \"{harness}\"\n  config_dir = \"{folder}\"\n")
    };
    let list = |of_login: &str| {
        let text = entry(BY_LOGIN, "studio", "subscription", of_login)
            + &entry(
                BY_KEY,
                "metered",
                "api",
                &profile("claude-code", "~/.claude-key"),
            );
        here.write("hive/accounts.toml", &text);
    };
    list(&(profile("codex", "~/.codex") + &profile("claude-code", "~/.claude-studio")));
    let studio = here.person().join(".claude-studio");
    here.set_up(&studio);
    here.set_up(&here.person().join(".claude-key"));
    let first = here.first();
    let workspace = places(&first)["shop"].workspace;
    let asked =
        |first: &First, account| starts(first, &placed(node(0x11), workspace, Some(account)));
    let given = asked(&first, account_of(BY_LOGIN)).expect("the profile of the account");
    assert_eq!(given, studio);
    // The look before a launch says of which account no session can start here, and the order passes it over.
    let cannot = |first: &First| {
        let mut cannot = first.looks(workspace, None, None).cannot;
        let mut of = |id: &str| cannot.remove(&id.parse().expect("an account"));
        (of(BY_LOGIN), of(BY_KEY))
    };
    let (of_login, of_key) = cannot(&first);
    assert_eq!(of_login, None);
    let of_key = of_key.expect("no session starts on an account without its key");
    let says = "pays by an API key, and the accounts file names none for it";
    assert!(of_key.starts_with(says), "{of_key}");
    for account in [None, Some(account_of(BY_LOGIN))] {
        Logins::stands(&first, account.as_ref()).expect("a login of its own");
        let login = first.login(account.as_ref()).expect("a login");
        assert!(matches!(login, Login::Profile));
    }
    let by_key = words(Logins::stands(&first, Some(&account_of(BY_KEY))));
    let says = "The account metered pays by an API key, and the accounts file names none for it";
    assert!(by_key.contains(says), "{by_key}");
    let by_key = words(asked(&first, account_of(BY_KEY)));
    assert!(by_key.contains(says), "{by_key}");
    let print = serde_json::from_str(r#"{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"}"#);
    let not_listed = words(asked(&first, account_of(SHOP)));
    assert!(
        not_listed.contains("does not hold the account"),
        "{not_listed}"
    );
    let by_print = words(asked(&first, print.expect("a fingerprint")));
    assert!(
        by_print.contains("in which profile it is signed in"),
        "{by_print}"
    );
    list(&profile("claude-code", "~/.claude-gone"));
    let of_gone = cannot(&here.first()).0.expect("its folder is gone");
    assert!(
        of_gone.contains(".claude-gone, which is not there"),
        "{of_gone}"
    );
    std::fs::create_dir(here.person().join(".claude-bare")).expect("a folder of the test");
    list(&profile("claude-code", "~/.claude-bare"));
    let bare = cannot(&here.first()).0.expect("nothing set it up");
    assert!(bare.contains("hive setup claude"), "{bare}");
    list(&profile("claude-code", "~/.claude-gone"));
    let gone = words(asked(&here.first(), account_of(BY_LOGIN)));
    assert!(
        gone.contains("for the account studio is not there"),
        "{gone}"
    );
    list(&profile("codex", "~/.codex"));
    let none = words(asked(&here.first(), account_of(BY_LOGIN)));
    assert!(
        none.contains("names no profile of Claude Code for the account studio"),
        "{none}"
    );
}

/// A folder in the place of the accounts file is not a list of nobody: the look before a launch says that it stands there,
/// until it is gone.
#[test]
fn a_folder_in_the_place_of_the_accounts_file_is_said() {
    let here = Placed::new("first-instead");
    let says = || {
        let first = here.first();
        let workspace = places(&first)["shop"].workspace;
        first.looks(workspace, None, None).instead
    };
    assert_eq!(says(), None);
    let folder = here.hive().join("accounts.toml");
    std::fs::create_dir(&folder).expect("a folder of the test");
    let words = says().expect("it stands there");
    let named = format!("the accounts file {}", folder.display());
    assert!(words.contains(&named), "{words}");
    std::fs::remove_dir(&folder).expect("it goes");
    here.write("hive/accounts.toml", "");
    assert_eq!(says(), None, "an empty list loads");
}

/// A role is refused before the launch is recorded, and a session without one gets no definition. What the
/// run is defined by is what a run that a hook opens is.
#[test]
fn a_launch_in_a_role_is_refused_and_a_run_names_what_the_files_define() {
    let here = Placed::new("first-role");
    let first = here.first();
    Definitions::stands(&first, None).expect("no role");
    let role: RoleName = "reviewer".parse().expect("a role");
    let refused = words(Definitions::stands(&first, Some(&role)));
    assert!(
        refused.contains("the role reviewer is not given to it"),
        "{refused}"
    );
    let shop = first.defined(project(SHOP)).expect("the definitions");
    assert!(
        !shop.definitions.is_empty(),
        "the file of the project counts for its run"
    );
}

/// The keeper of a session masks by the sanitizer of the daemon itself, so what the file `sanitizer.toml` adds
/// reaches it too. One of its own would know the vault alone.
#[test]
fn a_launch_is_given_the_sanitizer_that_the_daemon_goes_by() {
    let (of_the_daemon, ..) = guarding();
    let files = Placed::new("first-sanitizer").first().files;
    let given = seams(files, Some(of_the_daemon.clone())).sanitizer;
    let given = given.expect("the daemon gives a launch its sanitizer");
    let stood = given.stands();
    of_the_daemon.adds(InForce::default());
    assert_ne!(
        given.stands(),
        stood,
        "a launch is given another sanitizer than the one that the daemon is told of sanitizer.toml"
    );
}

/// A program that needs a shell is none, so a launch is refused before it is recorded and not by its keeper
/// after it.
#[test]
fn a_program_that_hive_cannot_start_by_itself_is_none() {
    let folder = TestHome::new("first-program").expect("a folder");
    let named = |name: &str| Some(folder.folder().join(name));
    assert_eq!(startable(None), None, "none is installed");
    for script in ["claude.cmd", "claude.ps1"] {
        assert_eq!(startable(named(script)), None, "{script}");
    }
    let native = named("claude.exe");
    assert_eq!(startable(native.clone()), native);
    let relative = Some(PathBuf::from("claude.exe"));
    assert_eq!(startable(relative), None, "by no whole path");
}

/// A router that says the same of each launch, and keeps what it was asked. The placement reads and writes
/// nothing by itself.
struct Says {
    became: launch::Became,
    asked: Vec<launch::ToPlace>,
    looked: Option<Looked>,
}

impl Writing for Says {
    fn view(&self, _: &mut dyn FnMut(&dyn Reader)) {
        panic!("the placement read the store");
    }

    fn writer(&mut self) -> Appends<'_> {
        panic!("the placement wrote an event");
    }
}

impl Deciding for Says {
    fn inbox(&mut self, _: &mut dyn FnMut(&Inbox)) -> Result<(), StoreError> {
        panic!("the placement read the inbox");
    }

    fn blobs(&mut self) -> &mut dyn Blobs {
        panic!("the placement asked for a body");
    }

    fn places(&mut self, asked: &launch::ToPlace) -> Result<launch::Became, StoreError> {
        self.asked.push(asked.clone());
        Ok(self.became.clone())
    }

    fn looked(&self) -> Option<&Looked> {
        self.looked.as_ref()
    }
}

/// A launch by the person goes to the router with the tier that they named, and what the router decided, the
/// events of it and what the budgets leave the session come back whole. A tier that nobody but a person may name
/// is refused, and the router is not asked.
#[test]
fn the_router_places_a_launch_and_says_what_the_budgets_leave_it() {
    let bytes = |n| [n; RANDOM_BYTES];
    let person = PersonId::new(start(), bytes(1));
    let run = RunId::new(start(), bytes(2));
    let asked = ToPlace {
        body: LaunchBody {
            project: project(SHOP),
            run: None,
            role: None,
            brief: "Pick the apples.".to_owned(),
            workspace: None,
            tier: Some(Tier::Fast),
            unknown_events: NonZeroU32::new(2),
        },
        actor: Some(Actor::Person { person }),
        node: node(7),
        at: start(),
        run,
        opens: true,
        agent: AgentId::new(start(), bytes(3)),
        session: SessionId::new(start(), bytes(4)),
    };
    let event = Event::new(EventFields {
        id: EventId::new(start(), bytes(5)),
        at: start(),
        node: node(7),
        source: Source::Hive,
        run: Some(run),
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Ended {
            outcome: RunOutcome::Met,
        }
        .into(),
    })
    .expect("an event");
    let folder = Folder::new("/work/shop").expect("a folder");
    let placement = placed(node(7), folder.workspace(node(7)), None);
    let here = Placed::new("first-router");
    let default = here.person().join(".claude");
    let router = ByTheRouter(Arc::new(here.first()));
    let files = &router.0.files;
    let looked = |on: &Path, why: Option<&str>| Looked {
        named: files.named(&files.snapshot()),
        on: BTreeMap::from([(on.to_owned(), why.map(str::to_owned))]),
        ..Looked::nothing_in(placement.workspace())
    };
    let left = Left::Within(Money::from_micros(250_000).expect("an amount"));
    let mut says = Says {
        became: launch::Became {
            placed: Ok(placement.clone()),
            kind: None,
            events: vec![event.clone()],
            unasked: None,
            left: left.clone(),
            asks: None,
            passes: None,
            pays: false,
        },
        asked: Vec::new(),
        looked: Some(looked(&default, None)),
    };

    let answer = router.place(&asked, &mut says).expect("it is placed");
    assert_eq!(answer.placement, placement);
    assert_eq!(answer.events, std::slice::from_ref(&event));
    assert_eq!(answer.left, left);
    assert!(answer.parent.is_none() && answer.step.is_none());
    let [to_place] = says.asked.as_slice() else {
        panic!("the router was asked {} times", says.asked.len());
    };
    assert_eq!(to_place.tier, Some((Tier::Fast, person)));
    assert_eq!(to_place.knows, NonZeroU32::new(2));
    assert_eq!(to_place.project, project(SHOP));
    assert_eq!((to_place.node, to_place.run), (asked.node, run));
    assert_eq!(
        (to_place.agent, to_place.session),
        (asked.agent, asked.session)
    );
    assert!(to_place.opens && to_place.role.is_none() && to_place.cap.is_none());

    // The look before the job holds it on the profile and in the workspace of the placement alone.
    let elsewhere = Looked {
        workspace: folder.workspace(node(8)),
        ..looked(&default, None)
    };
    for (found, words) in [
        (Some(looked(&default, Some("No yes."))), "No yes."),
        (Some(looked(&here.person(), None)), "did not look in time"),
        (Some(elsewhere), "did not look in time"),
        (None, "did not look in time"),
    ] {
        says.looked = found;
        let refused = self::words(router.place(&asked, &mut says));
        assert!(refused.contains(words), "{refused}");
    }
    says.looked = Some(looked(&default, None));

    // What the router refuses is said in its words, with its events for the log.
    says.became = launch::Became {
        events: vec![event.clone()],
        ..launch::Became::refused(NoLaunch::saying("The budget is spent.".to_owned()))
    };
    let refused = router.place(&asked, &mut says).expect_err("a refusal");
    let not = refused.get_ref().and_then(|error| error.downcast_ref());
    let not: &NotLaunched = not.expect("words for the person");
    assert_eq!(not.to_string(), "The budget is spent.");
    assert!(
        format!("{not:?}").contains(&event.id.to_string()),
        "{not:?}"
    );

    let by_an_agent = ToPlace {
        actor: Some(Actor::Agent { agent: asked.agent }),
        ..asked.clone()
    };
    let refused = words(router.place(&by_an_agent, &mut says));
    assert!(
        refused.contains("Only a person names the tier"),
        "{refused}"
    );
    assert_eq!(says.asked.len(), 6, "the router was not asked for it");
    let without_a_tier = ToPlace {
        body: LaunchBody {
            tier: None,
            ..asked.body.clone()
        },
        ..by_an_agent
    };
    let _ = words(router.place(&without_a_tier, &mut says));
    let last = says.asked.last().expect("the router was asked");
    assert_eq!(last.knows, None, "an agent says no yes of the person");
}

/// The text of a settings file with a hook that runs `command`.
fn hook(command: &str) -> String {
    serde_json::json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": command}]}]}})
        .to_string()
}

/// Where the folder of the project `shop` keeps its settings, below the folder of the test.
const SETTINGS: &str = "work/shop/.claude/settings.json";

/// A folder or a profile that brings a hook of its own launches nothing before the person said yes to it, and
/// nothing once it changed. The refusal says which of the two it is and gives the whole command that asks, with
/// the home where it is not the one of a new terminal. A rule that allows a call needs no yes, and a file that
/// does not read is named.
#[test]
fn a_launch_goes_on_where_the_person_said_yes_to_what_the_folder_brings() {
    let here = Placed::new("first-brings");
    let default = here.person().join(".claude");
    here.set_up(&default);
    let place = places(&here.first())["shop"].clone();
    let shop = PathBuf::from(place.folder.as_str());
    let of_shop = placed(node(0x11), place.workspace, None);
    let asked = || starts(&here.first(), &of_shop);
    let yes = || {
        let managed = here.first().managed;
        let brings =
            said::look(&here.hive(), &default, &shop, &managed, Ok(None)).expect("they read");
        said::keep(&here.hive(), &default, &shop, &brings).expect("the yes is kept");
    };
    here.write(SETTINGS, r#"{"permissions":{"allow":["Bash(ls:*)"]}}"#);
    assert_eq!(asked().expect("a rule asks nothing"), default);

    let command = format!(
        "hive steer launch {} --brief \"...\" with HIVE_HOME set to {}. It lists them, asks you once and launches.",
        quoted(&shop).expect("a form").word,
        quoted(&here.hive()).expect("a form").word
    );
    let refused = |says: &str| {
        let refused = words(asked());
        assert!(refused.ends_with(&command), "{command}\n{refused}");
        let says = format!(" brings hooks, servers or the like {NO_YES}{says}. On the machine");
        assert!(refused.contains(&says), "{says}\n{refused}");
    };
    here.write(SETTINGS, &hook("one"));
    refused("");
    yes();
    assert_eq!(asked().expect("the person said yes"), default);
    here.write(SETTINGS, &hook("two"));
    refused(": 1 of them came or changed since your last yes");
    yes();
    // The profile is held to it as the folder is.
    let sower = "person/.claude/agents/sower.md";
    here.write(sower, "---\nlater: 1\n---\n");
    refused(": 1 of them came or changed since your last yes");
    yes();
    assert_eq!(asked().expect("the person said yes"), default);
    here.write(sower, "---\nlater: 2\n---\n");
    refused(
        " as they stand now: a value or a file behind one of them changed since your last yes, or one is gone",
    );

    here.write("work/shop/.mcp.json", &" ".repeat(2 * 1024 * 1024));
    let refused = words(asked());
    let says = "this does not read: the workspace's .mcp.json: ";
    assert!(refused.contains(says), "{refused}");
}

/// The command of the refusal runs nothing that stands in the name of a folder, and names the tier that the
/// person chose. For the home of a new terminal it names none, and where a path has no form that a shell reads
/// there is no command, but what to do in words.
#[test]
fn the_command_of_a_refusal_is_one_that_can_be_typed() {
    let here = Placed::new("first-command");
    let mut first = here.first();
    let folder = here.home.folder().join("a$(touch ran)b");
    let typed = first.to_type(&folder, Some(Tier::Deep));
    let word = quoted(&folder).expect("a form").word;
    assert!(word.starts_with('\''), "{word}");
    let command =
        format!(": hive steer launch {word} --tier deep --brief \"...\" with HIVE_HOME set to ");
    assert!(typed.contains(&command), "{typed}");
    assert_eq!(typed.contains("in PowerShell"), cfg!(windows), "{typed}");

    let moves = here.home.folder().join("a\u{202e}b");
    let typed = first.to_type(&moves, None);
    assert!(
        !typed.contains('"') && !typed.contains("a\u{202e}b"),
        "{typed}"
    );
    assert!(
        typed.contains("in that folder, for the home of this daemon"),
        "{typed}"
    );

    let ids = here.ids();
    let hive = here.person().join(".hive");
    first.files = OfFiles::read(&hive, ids, &FilesOnDisk, Some(here.person()));
    let typed = first.to_type(&folder, None);
    assert!(
        typed.ends_with(&format!("{word} --brief \"...\"")),
        "{typed}"
    );
}

/// The profile of an account is held to the yes as the default one is, each by a yes of its own.
#[test]
fn the_profile_of_an_account_is_held_to_the_yes() {
    let here = Placed::new("first-account-yes");
    here.write(
        "hive/accounts.toml",
        &format!("[[account]]\nid = \"{BY_LOGIN}\"\nname = \"studio\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-studio\"\n"),
    );
    let studio = here.person().join(".claude-studio");
    let default = here.person().join(".claude");
    here.set_up(&studio);
    here.set_up(&default);
    let place = places(&here.first())["shop"].clone();
    let asked = |account| starts(&here.first(), &placed(node(0x11), place.workspace, account));
    let on_studio = || asked(Some(account_of(BY_LOGIN)));
    assert_eq!(on_studio().expect("nothing is brought"), studio);
    here.write(
        "person/.claude-studio/agents/sower.md",
        "---\nlater: 1\n---\n",
    );
    assert!(words(on_studio()).contains(NO_YES));
    assert_eq!(
        asked(None).expect("the other profile brings nothing"),
        default
    );
    let shop = Path::new(place.folder.as_str());
    let brings = said::look(&here.hive(), &studio, shop, &[], Ok(None)).expect("they read");
    said::keep(&here.hive(), &studio, shop, &brings).expect("the yes is kept");
    assert_eq!(on_studio().expect("the person said yes"), studio);
}

/// What was let start is asked about once more right before it does.
#[test]
fn a_launch_is_looked_at_again_before_it_starts() {
    let here = Placed::new("first-again");
    let default = here.person().join(".claude");
    here.set_up(&default);
    let first = here.first();
    let place = places(&first)["shop"].clone();
    let session = SessionId::new(start(), [4; RANDOM_BYTES]);
    let launch = Launch::new(
        session,
        placed(node(0x11), place.workspace, None),
        PathBuf::from(place.folder.as_str()),
        default,
        "Pick the apples.".to_owned(),
    );
    first.still(&launch).expect("nothing is brought");
    here.write(SETTINGS, &hook("one"));
    assert!(words(first.still(&launch)).contains(NO_YES));
    here.write(SETTINGS, r#"{"disableAllHooks":true}"#);
    assert!(words(first.still(&launch)).contains("turns every hook off"));
}

/// Nor does it start where its folder went behind the look, or gave its name to another one.
#[test]
fn a_launch_starts_in_the_folder_that_was_looked_at_and_in_no_other() {
    const WHERE: &str = "First::still in crates/hive/src/daemon/launching/first.rs";
    let here = Placed::new("first-folder-again");
    let default = here.person().join(".claude");
    here.set_up(&default);
    let first = here.first();
    let place = places(&first)["shop"].clone();
    let launch = Launch::new(
        SessionId::new(start(), [7; RANDOM_BYTES]),
        placed(node(0x11), place.workspace, None),
        PathBuf::from(place.folder.as_str()),
        default,
        "Pick the apples.".to_owned(),
    );
    first.still(&launch).expect("the folder is there");
    let away = here.folder("away");
    std::fs::rename(here.folder("shop"), &away).expect("the folder goes");
    let gone = words(first.still(&launch));
    assert!(gone.contains("not there any more"), "{gone}: {WHERE}");
    link_to_folder(&here.folder("farm"), &here.folder("shop"));
    let another = words(first.still(&launch));
    assert!(
        another.contains("leads to another folder"),
        "{another}: {WHERE}"
    );
}

/// The yes of the person opens no launch that managed settings refuse, whether the administrator wrote them, or
/// they stand in the copy that the harness keeps of a server's, or in the policy of the user. It is refused
/// before it is recorded and right before it starts, and goes on once they are gone.
#[test]
fn managed_settings_refuse_a_launch_that_the_person_said_yes_to() {
    let here = Placed::new("first-managed");
    let default = here.person().join(".claude");
    here.set_up(&default);
    here.write(SETTINGS, &hook("one"));
    let first = here.first();
    let place = places(&first)["shop"].clone();
    let shop = PathBuf::from(place.folder.as_str());
    let of_shop = placed(node(0x11), place.workspace, None);
    let brings =
        said::look(&here.hive(), &default, &shop, &first.managed, Ok(None)).expect("they read");
    said::keep(&here.hive(), &default, &shop, &brings).expect("the yes is kept");
    let launch = Launch::new(
        SessionId::new(start(), [5; RANDOM_BYTES]),
        of_shop.clone(),
        shop,
        default.clone(),
        "Pick the apples.".to_owned(),
    );
    let goes_on = || {
        assert_eq!(
            starts(&first, &of_shop).expect("the person said yes"),
            default
        );
        first.still(&launch).expect("the person said yes");
    };
    goes_on();
    for file in [
        "managed.json",
        "person/.claude/remote-settings.json",
        "policy.json",
    ] {
        here.write(file, r#"{"allowManagedHooksOnly": true}"#);
        for refused in [words(starts(&first, &of_shop)), words(first.still(&launch))] {
            assert!(
                refused.contains("allowManagedHooksOnly"),
                "{file}: {refused}"
            );
        }
        here.write(file, "{}");
        goes_on();
    }
}
