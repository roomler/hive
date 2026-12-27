//! The daemon decides no session of a project whose files disagree and whose ways give the tier of the
//! session two models (`hive_router::rules::files`, Files that disagree): as the files stand on the disk,
//! after a scan that finds them changed, and after a restart, by the registry that the daemon keeps
//! (`hive::daemon::defined`) and the policies by which its writer of shadow mode decides a session.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive::daemon::defined::Watching;
use hive::daemon::hub::Checkouts;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::id::{
    AgentId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::place::Folder;
use hive_core::placement::{Placement, PlacementFields, Tier};
use hive_core::time::{Duration, Timestamp};
use hive_registry::file::Disk as FilesOnDisk;
use hive_registry::version::SCAN_EVERY_MS;
use hive_router::contract::Policy;
use hive_router::shadow::decide::Facts;
use hive_router::shadow::writer::OfRoutes;
use hive_store::ingest::Home;
use hive_store::ingest::places::Disk;
use hive_testkit::runner::home::Home as TestHome;

/// Where the rule is stated.
const RULE: &str = "Files that disagree, in crates/hive-router/src/rules/files.rs";

/// The projects of the test: the home keeps the first two, and the third lies in a repository.
const CLIENTS: &str = "019af463-8f9b-7001-8203-040506070809";
const PLAY: &str = "019af463-8f9b-7002-8203-040506070809";
const SHOP: &str = "019af463-8f9b-7003-8203-040506070809";

fn start() -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
}

fn ids() -> Home {
    Home {
        node: NodeId::new(start(), [0x11; RANDOM_BYTES]),
        person: PersonId::new(start(), [0x12; RANDOM_BYTES]),
        unfiled: ProjectId::new(start(), [0x13; RANDOM_BYTES]),
    }
}

/// Writes a file, its folders made.
fn write(file: &Path, text: &str) {
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folders of a file");
    std::fs::write(file, text).expect("a file of the test");
}

/// A router file with a pin, a rule and a default tier.
fn router(name: &str, default: &str) -> String {
    format!(
        "[[rule]]\nname = \"{name}-pin\"\npin = true\nmatch = {{ kind = \"review\" }}\ntier = \"deep\"\n\n\
         [[rule]]\nname = \"{name}-rule\"\ntier = \"fast\"\n\n[default]\ntier = \"{default}\"\n"
    )
}

/// The file of a checkout of the shop, below a parent.
fn declare(checkout: &Path, parent: &str) {
    let text = format!("id = \"{SHOP}\"\nname = \"shop\"\nparent = \"{parent}\"\n");
    write(&checkout.join(".hive").join("project.toml"), &text);
}

/// The daemon's registry over a home, as a start of the daemon loads it.
fn started(home: &Path, clock: &Arc<SimulatedClock>) -> (Watching, Arc<dyn Checkouts>) {
    let clock = Arc::clone(clock) as Arc<dyn Clock>;
    let (files, places) = (Arc::new(FilesOnDisk), Arc::new(Disk));
    let watching = Watching::load(home, ids(), clock, files, places, None);
    let checkouts = watching.checkouts(None);
    (watching, checkouts)
}

/// A session starts in a folder, so its checkout is loaded.
fn starts(checkouts: &dyn Checkouts, folder: &Path) {
    let folder = Folder::new(folder.display().to_string()).expect("a folder");
    assert!(checkouts.below(&folder).is_some(), "a checkout");
}

/// The policy of what the routes give, or `None` where the session waits.
fn policy_of(given: impl Into<OfRoutes>) -> Option<Policy> {
    match given.into() {
        OfRoutes::By(policy) => Some(policy),
        _ => None,
    }
}

/// The routes by which the writer decides a session of the shop now, and its default tier, or `None`
/// where the session waits.
fn routes(checkouts: &dyn Checkouts) -> Option<(Vec<String>, Tier)> {
    let facts = Facts {
        session: SessionId::new(start(), [0x21; RANDOM_BYTES]),
        agent: AgentId::new(start(), [0x22; RANDOM_BYTES]),
        run: RunId::new(start(), [0x23; RANDOM_BYTES]),
        project: SHOP.parse().expect("an id"),
        started_at: start(),
        role: None,
        found: Placement::new(PlacementFields::Observed {
            harness: "claude-code".parse().expect("a harness"),
            node: ids().node,
            workspace: WorkspaceId::new(start(), [0x24; RANDOM_BYTES]),
            model: None,
            effort: None,
            account: None,
        })
        .expect("an observed placement"),
    };
    let policy = policy_of(checkouts.policies().policy(&facts, None))?;
    let names = policy.routes.iter().map(|route| route.name.to_string());
    Some((names.collect(), policy.default))
}

/// A home with the two projects that may stand above the shop, and two clones of the repository of the shop, the
/// first with its files.
fn two_clones(name: &str) -> (TestHome, [PathBuf; 2]) {
    let home = TestHome::new(name).expect("a home of the test");
    let clones = ["shop", "shop-clone"].map(|name| home.folder().join("work").join(name));
    for (name, id) in [("clients", CLIENTS), ("play", PLAY)] {
        let folder = home.folder().join("projects").join(name);
        write(&folder.join("project.toml"), &format!("id = \"{id}\"\n"));
        write(&folder.join("router.toml"), &router(name, "bulk"));
    }
    // Below `play` the tier of the session is another model.
    let dial = "\n[tiers.claude-code]\nfast = { model = \"m-play\" }\n";
    let play = home.folder().join("projects").join("play");
    write(&play.join("router.toml"), &(router("play", "bulk") + dial));
    for clone in &clones {
        write(&clone.join(".git").join("HEAD"), "ref: refs/heads/main\n");
    }
    let [shop, _] = &clones;
    declare(shop, "clients");
    write(
        &shop.join(".hive").join("router.toml"),
        &router("shop", "max"),
    );
    (home, clones)
}

/// The files that disagree are those of two clones, of which none goes before the other. The file of a worktree gives
/// way to the one of its main checkout (docs/concepts/project.md).
#[test]
fn the_daemon_decides_no_session_while_the_files_of_its_project_disagree() {
    let names = ["clients-pin", "shop-pin", "shop-rule", "clients-rule"];
    let names = names.iter().map(|one| (*one).to_owned()).collect();
    let agreed = Some((names, Tier::Max));

    let clock = Arc::new(SimulatedClock::new(start()));
    let every = Duration::from_millis(SCAN_EVERY_MS).expect("a duration");
    let (home, [shop, _]) = two_clones("routes-one-clone");
    let (_, checkouts) = started(home.folder(), &clock);
    starts(checkouts.as_ref(), &shop);
    assert_eq!(routes(checkouts.as_ref()), agreed, "one clone alone");

    // The file of the other clone says another parent from the start on, so the files never agreed. The home is
    // another one, since a home may keep what they once agreed on.
    let (home, [shop, clone]) = two_clones("routes-disagree");
    declare(&clone, "play");
    let (mut watching, checkouts) = started(home.folder(), &clock);
    starts(checkouts.as_ref(), &shop);
    starts(checkouts.as_ref(), &clone);
    assert_eq!(routes(checkouts.as_ref()), None, "{RULE}");
    clock.advance(every);
    watching.scan();
    assert_eq!(routes(checkouts.as_ref()), None, "{RULE}");
    let (mut watching, checkouts) = started(home.folder(), &clock);
    starts(checkouts.as_ref(), &shop);
    starts(checkouts.as_ref(), &clone);
    assert_eq!(routes(checkouts.as_ref()), None, "after a restart: {RULE}");

    // The files agree.
    declare(&clone, "clients");
    clock.advance(every);
    assert!(watching.scan().is_some(), "the scan sees the change");
    assert_eq!(routes(checkouts.as_ref()), agreed, "the files agree");
}

/// On the disk of a system with links: the project file of the checkout is a link out of it, a link to
/// itself, or in a folder that nobody may list. The session gets no policy, also beside another checkout
/// that declares the project.
#[cfg(unix)]
#[test]
fn a_checkout_whose_project_file_cannot_be_read_gives_no_policy() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use hive_registry::file::Root;
    use hive_registry::kinds::every;
    use hive_registry::registry::{Origin, load};
    use hive_router::rules::files::levels;

    let home = TestHome::new("routes-unread").expect("a home of the test");
    let (own, other) = (home.folder().join("own"), home.folder().join("other"));
    let folder = own.join(".hive");
    let file = folder.join("project.toml");
    declare(&other, "clients");
    let clients = home.folder().join("projects").join("clients");
    write(
        &clients.join("project.toml"),
        &format!("id = \"{CLIENTS}\"\n"),
    );
    std::fs::create_dir_all(&folder).expect("the folder of the checkout");
    let shop = SHOP.parse().expect("an id");
    let root = |checkout: &Path| Root::Repository(checkout.to_owned());
    let given = |with_other: bool| {
        let mut roots = vec![Root::Home(home.folder().to_owned()), root(&own)];
        roots.extend(with_other.then(|| root(&other)));
        let snapshot = load(&every(), &roots, &FilesOnDisk);
        levels(&snapshot, shop, Some(&Origin::Root(root(&own))))
    };
    let states: [(&str, &dyn Fn()); 2] = [
        ("a link out of the checkout", &|| {
            symlink(other.join(".hive").join("project.toml"), &file).expect("a link");
        }),
        ("a link to itself", &|| {
            symlink(&file, &file).expect("a link")
        }),
    ];
    for (what, make) in states {
        make();
        assert_eq!(given(false), None, "{what}: {RULE}");
        assert_eq!(given(true), None, "{what}: {RULE}");
        std::fs::remove_file(&file).expect("the link goes");
    }

    declare(&own, "clients");
    assert!(given(false).is_some(), "a file that loads");
    let mode = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    mode(0o000).expect("a folder that nobody may list");
    // The administrator lists it all the same.
    let refused = std::fs::read_dir(&folder).is_err();
    let got = (given(false).is_none(), given(true).is_none());
    mode(0o700).expect("the folder of the checkout");
    assert_eq!(got, (refused, refused), "{RULE}");
}

/// A router file in reach that is a link out of its checkout, or a link to itself, is never read: the
/// launch waits and the reason names it, in the checkout of the session and in one of a project above.
#[cfg(unix)]
#[test]
fn a_router_file_that_is_a_link_out_or_a_loop_makes_the_launch_wait() {
    use std::os::unix::fs::symlink;

    use hive_registry::file::Root;
    use hive_registry::kinds::every;
    use hive_registry::registry::{Origin, load};
    use hive_router::rules::files::ways;
    use hive_router::rules::ways::Why;

    let home = TestHome::new("routes-link").expect("a home of the test");
    let (own, above) = (home.folder().join("own"), home.folder().join("above"));
    declare(&own, "clients");
    let clients = format!("id = \"{CLIENTS}\"\nname = \"clients\"\n");
    write(&above.join(".hive").join("project.toml"), &clients);
    let outside = home.folder().join("outside.toml");
    write(&outside, &router("clients", "bulk"));
    let shop = SHOP.parse().expect("an id");
    let root = |checkout: &Path| Root::Repository(checkout.to_owned());
    let waits = || {
        let roots = [
            Root::Home(home.folder().to_owned()),
            root(&own),
            root(&above),
        ];
        let snapshot = load(&every(), &roots, &FilesOnDisk);
        ways(&snapshot, shop, Some(&Origin::Root(root(&own)))).waits
    };
    assert_eq!(waits(), None, "no router file at all");
    for checkout in [&own, &above] {
        let file = checkout.join(".hive").join("router.toml");
        for to in [&outside, &file] {
            symlink(to, &file).expect("a link");
            let why = Why::NeverLoaded {
                file: file.display().to_string(),
            };
            assert_eq!(waits(), Some(why), "{} to {}", file.display(), to.display());
            std::fs::remove_file(&file).expect("the link goes");
        }
    }
    // The person's own file in the home, whose links may lead out.
    let file = home.folder().join("router.toml");
    symlink(&file, &file).expect("a link");
    let why = Why::NeverLoaded {
        file: file.display().to_string(),
    };
    assert_eq!(waits(), Some(why), "the home's file leads to itself");
}
